//! The port plan: one hub port from a connection to a device the host can enumerate.

use super::*;

/// **How long a connection must hold still before the host resets the port**: 100 milliseconds,
/// the attach debounce interval `TATTDB` (USB 2.0 section 7.1.7.3). The interval starts when the
/// host learns of the connection and starts again after a disconnect.
///
/// [`PortConnection`] reads the port's status once at each end of the interval. Nothing between
/// is missed: the hub sets `C_PORT_CONNECTION` on any change of the connection (USB 2.0 section
/// 11.24.2.7.2.1) and keeps it set until the host clears it, so one read at the end shows any
/// disconnect within the interval.
pub const CONNECTION_DEBOUNCE_MILLISECONDS: u16 = 100;
/// **How long [`PortConnection`] waits for a connection to hold still** before it gives up: one
/// second, ten debounce intervals. The specification sets no limit, and neither OpenBSD nor
/// FreeBSD bounds a debounce, since each waits once and then resets. Ten tries is the bound
/// OpenBSD's `usbd_reset_port` (`sys/dev/usb/usb_subr.c`) gives a reset.
pub const CONNECTION_DEBOUNCE_TIMEOUT_MILLISECONDS: u16 = 1000;
/// **How often [`PortConnection`] reads a port's status while the hub resets it**: every 10
/// milliseconds, the shortest reset a hub drives, which USB 2.0 section 7.1.7.5 names `TDRST`, so
/// the first read comes no earlier than a reset can end.
pub const RESET_POLL_MILLISECONDS: u16 = 10;
/// **How long [`PortConnection`] waits for a hub to end a port's reset** before it gives up: 500
/// milliseconds, the ten reads of OpenBSD's `usbd_reset_port` (`sys/dev/usb/usb_subr.c`), each
/// `USB_PORT_RESET_DELAY` of 50 milliseconds (`sys/dev/usb/usb.h`) after the last; NetBSD's is the
/// same. A hub drives the reset for 10 to 20 milliseconds, the `TDRST` of USB 2.0 section 11.5.1.5
/// and Table 7-13, so this leaves room for a slow hub and a slow host.
pub const RESET_TIMEOUT_MILLISECONDS: u16 = 500;
/// **How long [`PortConnection`] waits for a hub to end a USB 3 port's warm reset** before it
/// gives up: 1000 milliseconds, the bound FreeBSD's `usbd_req_warm_reset_port`
/// (`sys/dev/usb/usb_request.c`) gives its polls. The plan polls every
/// [`RESET_POLL_MILLISECONDS`]; FreeBSD polls every 50 milliseconds by default.
pub const WARM_RESET_TIMEOUT_MILLISECONDS: u16 = 1000;
/// **How long a device may take to recover from a reset** before the host sends it a request:
/// 250 milliseconds, OpenBSD's `USB_PORT_RESET_RECOVERY` (`sys/dev/usb/usb.h`).
///
/// The specification asks for at least 10 milliseconds (`TRSTRCY`, USB 2.0 sections 7.1.7.5 and
/// 9.2.6.2). OpenBSD keeps that value under `#if 0` and uses 250 to allow for devices that do not
/// conform. That is the same branch of the header [`RESET_TIMEOUT_MILLISECONDS`] comes from.
/// NetBSD and FreeBSD wait 20 milliseconds.
pub const RESET_RECOVERY_MILLISECONDS: u16 = 250;

/// **Power on every port of a hub**: `SetPortFeature(PORT_POWER)` for ports 1 to
/// [`HubDescriptor::ports`], in order (USB 2.0 section 11.11). After the last, the host waits
/// [`HubDescriptor::power_on_to_power_good_milliseconds`] before it reads a port's status. A hub
/// that switches no power, or switches all its ports together, accepts the request on each port
/// all the same (USB 2.0 section 11.24.2.13), so the host sends it to every hub.
///
/// A USB 3 hub's ports are powered one at a time with [`set_port_power`] over the count
/// [`SuperSpeedHubDescriptor::ports`] gives, which is the same request.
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
#[doc(alias = "PORT_POWER")]
pub fn power_on_all_ports(descriptor: &HubDescriptor) -> impl Iterator<Item = SetupPacket> + use<> {
    (1..=descriptor.ports())
        .filter_map(NonZeroU8::new)
        .map(set_port_power)
}

/// **What [`PortConnection::action`] asks the host to do.**
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortAction {
    /// Send this request to the hub's control endpoint, then hand the data stage's bytes to
    /// [`PortConnection::advance`]: the four bytes of a [`get_port_status`], or none for the
    /// requests that carry no data stage.
    Request(SetupPacket),
    /// Wait this many milliseconds, then call [`PortConnection::advance`] with no bytes.
    Wait {
        /// How long to wait.
        milliseconds: u16,
    },
}

/// **What [`PortConnection::advance`] answers**: the plan with its next action, or how the port
/// ended.
///
/// A later release may report how a port ended in a new way, such as a change read during a
/// debounce or a reset, so a `match` on it ends in a wildcard arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[must_use = "the plan continues only through the value `Continue` carries"]
#[non_exhaustive]
pub enum PortProgress {
    /// Carry out the returned plan's [`PortConnection::action`].
    Continue(PortConnection),
    /// The port is reset and enabled and the reset recovery time has passed: a device at `speed`
    /// answers at address 0, and the host enumerates it. A plan started with
    /// [`PortConnection::after_status_change`] ends here only after a connection change, so a device the host
    /// had on this port is gone and the host tears it down first.
    Enabled {
        /// The device's speed, as the port's status reports it.
        speed: Speed,
    },
    /// Nothing is plugged into the port, or the device was unplugged before its port was enabled.
    /// Every change bit the port reported is cleared. A device the host had on this port is gone.
    Empty,
    /// A status change that was not a connection change, such as the end of a suspend, an
    /// over-current or the hub disabling the port: the change bits are cleared, and the status is
    /// as the hub reported it before they were. The plan does not say whether the device is still
    /// usable, so the host reads the status. A port the hub disabled (`C_PORT_ENABLE` with the
    /// port no longer enabled, USB 2.0 section 11.24.2.7.2.2) has lost its device: the host tears
    /// it down, and may start a new plan with [`PortConnection::new`]. A port the hub no longer
    /// powers, as after an over-current, has lost its device too, and the host powers it again
    /// before it starts a new plan.
    OtherChange(HighSpeedPort),
    /// The same for a USB 3 port: a link-state change, such as U3, Recovery or the inactive state, an
    /// over-current or a configuration error. A USB 3 hub has no enable change, so a port it
    /// disabled shows as a link-state change to [`LinkState::Disabled`] or
    /// [`LinkState::Inactive`]. A link-state change clears the same way, and the host reads the
    /// link state in the returned status.
    SuperSpeedOtherChange(SuperSpeedPort),
}

/// How the plan reads a port's status and acknowledges its changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PortKind {
    /// A USB 2.0 port, whose status is [`HighSpeedPort`].
    Usb2,
    /// A USB 3 port, whose status is [`SuperSpeedPort`].
    SuperSpeed,
}

impl PortKind {
    /// Parse a `GET_STATUS` reply as this kind of port reads it.
    fn parse(self, reply: &[u8]) -> Result<ObservedStatus, StatusReplyError> {
        Ok(match self {
            PortKind::Usb2 => ObservedStatus::Usb2(HighSpeedPort::parse(reply)?),
            PortKind::SuperSpeed => ObservedStatus::SuperSpeed(SuperSpeedPort::parse(reply)?),
        })
    }
}

/// A port's status as either kind of port reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ObservedStatus {
    /// A USB 2.0 port's status.
    Usb2(HighSpeedPort),
    /// A USB 3 port's status.
    SuperSpeed(SuperSpeedPort),
}

impl ObservedStatus {
    /// Whether a device is plugged into the port.
    pub(crate) const fn is_connected(self) -> bool {
        match self {
            ObservedStatus::Usb2(status) => status.is_connected(),
            ObservedStatus::SuperSpeed(status) => status.is_connected(),
        }
    }

    /// Whether the port is powered.
    pub(crate) const fn is_powered(self) -> bool {
        match self {
            ObservedStatus::Usb2(status) => status.is_powered(),
            ObservedStatus::SuperSpeed(status) => status.is_powered(),
        }
    }

    /// Whether the port is enabled and carries traffic.
    pub(crate) const fn is_enabled(self) -> bool {
        match self {
            ObservedStatus::Usb2(status) => status.is_enabled(),
            ObservedStatus::SuperSpeed(status) => status.is_enabled(),
        }
    }

    /// The device's speed when the port reports one.
    pub(crate) const fn speed(self) -> Option<Speed> {
        match self {
            ObservedStatus::Usb2(status) => status.speed(),
            ObservedStatus::SuperSpeed(status) => status.speed(),
        }
    }

    /// Whether the connection changed.
    pub(crate) const fn has_connection_change(self) -> bool {
        match self {
            ObservedStatus::Usb2(status) => status.has_changed(PortChange::Connection),
            ObservedStatus::SuperSpeed(status) => {
                status.has_changed(SuperSpeedPortChange::Connection)
            }
        }
    }

    /// Whether the port finished a reset.
    pub(crate) const fn has_reset_change(self) -> bool {
        match self {
            ObservedStatus::Usb2(status) => status.has_changed(PortChange::Reset),
            ObservedStatus::SuperSpeed(status) => status.has_changed(SuperSpeedPortChange::Reset),
        }
    }

    /// Whether the port finished a warm reset. Only a USB 3 port has one.
    pub(crate) const fn has_warm_reset_change(self) -> bool {
        match self {
            ObservedStatus::Usb2(_) => false,
            ObservedStatus::SuperSpeed(status) => {
                status.has_changed(SuperSpeedPortChange::WarmReset)
            }
        }
    }

    /// Whether the port's link state needs a warm reset before a hot reset.
    pub(crate) const fn requires_warm_reset(self) -> bool {
        match self {
            ObservedStatus::Usb2(_) => false,
            ObservedStatus::SuperSpeed(status) => status.link_state().requires_warm_reset(),
        }
    }

    /// The change bits the hub set.
    pub(crate) const fn change_bits(self) -> u16 {
        match self {
            ObservedStatus::Usb2(status) => status.change_word(),
            ObservedStatus::SuperSpeed(status) => status.change_word(),
        }
    }

    /// The change as the host reports it.
    pub(crate) fn other_change(self) -> PortProgress {
        match self {
            ObservedStatus::Usb2(status) => PortProgress::OtherChange(status),
            ObservedStatus::SuperSpeed(status) => PortProgress::SuperSpeedOtherChange(status),
        }
    }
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
/// with [`PortConnection::new`], and for a USB 3 port with [`PortConnection::new_super_speed`],
/// after it moves a port it disabled back to [`LinkState::ReceiveDetect`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum PortConnectionError {
    /// A `GET_STATUS` reply was refused.
    StatusReply(StatusReplyError),
    /// The port has no power. Power it with [`power_on_all_ports`] first.
    NotPowered,
    /// The connection did not hold still for [`CONNECTION_DEBOUNCE_MILLISECONDS`] within
    /// [`CONNECTION_DEBOUNCE_TIMEOUT_MILLISECONDS`].
    ConnectionUnstable,
    /// The hub did not report the end of the reset (`C_PORT_RESET`) within
    /// [`RESET_TIMEOUT_MILLISECONDS`]. It may still be resetting the port, or it may have enabled
    /// the port without setting the bit.
    ResetTimedOut,
    /// The hub did not report the end of a USB 3 port's warm reset (`C_BH_PORT_RESET`) within
    /// [`WARM_RESET_TIMEOUT_MILLISECONDS`]. It may still be warming the port, or it may have
    /// retrained the link without setting the bit.
    WarmResetTimedOut,
    /// The hub ended the reset without enabling the port, which it does when the device does not
    /// answer the reset as a device of any speed should.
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

/// Where the plan is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stage {
    /// Read the port's status, then go on in `phase`.
    ReadStatus(Phase),
    /// Clear the lowest change bit in `pending`, then the rest, then decide on `status` in
    /// `phase`.
    Clear {
        pending: u16,
        status: ObservedStatus,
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

/// **One port of a hub, from a connection to a device the host can enumerate** (USB 2.0 sections
/// 7.1.7.3, 7.1.7.5 and 11.24.2). The plan reads the port's status and clears every change bit it
/// reports. It waits for the connection to hold still for [`CONNECTION_DEBOUNCE_MILLISECONDS`],
/// resets the port and waits for the hub to end the reset. Then it checks that the port is
/// enabled and waits the reset recovery time. It ends in [`PortProgress::Enabled`] with the
/// device's speed, and the host then enumerates the device at address 0 at that speed, routed to
/// this port.
///
/// It is pure computation: it builds each request and reads each reply, and the host carries the
/// requests and keeps the time. [`PortConnection::advance`] takes the plan by value, so a plan
/// that has ended cannot be driven further. Every request it builds goes to its own port.
///
/// Start one with [`PortConnection::new`] for each USB 2.0 port after the hub is powered on, and
/// with [`PortConnection::after_status_change`] for each one the status change endpoint names
/// ([`HubDescriptor::status_changes`]). A USB 3 hub starts a plan with
/// [`PortConnection::new_super_speed`] or [`PortConnection::after_status_change_super_speed`]; its
/// plan warms a link that needs it before the hot reset. Only one device may answer at address 0
/// at a time, so a host brings up one port and enumerates its device to the end of `SET_ADDRESS`
/// before it resets the next. [`PortConnection::action`] shows the host's loop.
///
/// The plan sets no limit on how many times it resets a port. A connection change read during a
/// reset starts the debounce again, so a hub that reports a new connection during every reset
/// keeps the plan running; each debounce and each reset is bounded, and the host may give up on
/// its own clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PortConnection {
    pub(crate) port: NonZeroU8,
    pub(crate) kind: PortKind,
    pub(crate) stage: Stage,
}

impl PortConnection {
    /// The plan for `port` of a USB 2.0 hub just powered on: debounce whatever the port shows,
    /// then reset it if a device holds still on it. It reads the USB 2.0 status layout, with power
    /// at bit 8, so a port of a USB 3 hub takes [`PortConnection::new_super_speed`] instead.
    pub const fn new(port: NonZeroU8) -> PortConnection {
        PortConnection {
            port,
            kind: PortKind::Usb2,
            stage: Stage::ReadStatus(Phase::Debounce {
                elapsed: 0,
                connected: None,
            }),
        }
    }

    /// The plan for `port` of a USB 3 hub just powered on: debounce whatever the port shows,
    /// warm-reset a link state that needs one, then hot-reset it if a device holds still on it.
    pub const fn new_super_speed(port: NonZeroU8) -> PortConnection {
        PortConnection {
            port,
            kind: PortKind::SuperSpeed,
            stage: Stage::ReadStatus(Phase::Debounce {
                elapsed: 0,
                connected: None,
            }),
        }
    }

    /// The plan for a USB 2.0 `port` after the status change endpoint named it: read and clear
    /// its changes, then bring it up if the connection changed, or report
    /// [`PortProgress::OtherChange`] if not.
    pub const fn after_status_change(port: NonZeroU8) -> PortConnection {
        PortConnection {
            port,
            kind: PortKind::Usb2,
            stage: Stage::ReadStatus(Phase::Changed),
        }
    }

    /// The plan for a USB 3 `port` after the status change endpoint named it: read and clear its
    /// changes, then bring it up if the connection changed, or report
    /// [`PortProgress::SuperSpeedOtherChange`] if not.
    pub const fn after_status_change_super_speed(port: NonZeroU8) -> PortConnection {
        PortConnection {
            port,
            kind: PortKind::SuperSpeed,
            stage: Stage::ReadStatus(Phase::Changed),
        }
    }

    /// The port this plan drives.
    pub const fn port(&self) -> NonZeroU8 {
        self.port
    }

    /// Whether this plan reads a USB 3 port's status and changes.
    pub const fn is_super_speed(&self) -> bool {
        matches!(self.kind, PortKind::SuperSpeed)
    }

    /// **What the host does next.**
    ///
    /// # Examples
    ///
    /// The host's loop, with the hub played by a stand-in that answers as QEMU's `usb-hub` does with
    /// a full-speed keyboard on port 1:
    ///
    /// ```
    /// use core::num::NonZeroU8;
    /// use universal_serial_bus_host::descriptor::Speed;
    /// use universal_serial_bus_host::hub::{
    ///     PortAction, PortConnection, PortConnectionError, PortProgress,
    /// };
    ///
    /// # fn main() -> Result<(), PortConnectionError> {
    /// let mut status = [0x01, 0x01, 0x01, 0x00]; // connected and powered, connection changed
    /// let mut port = PortConnection::new(NonZeroU8::new(1).unwrap());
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
    ///         PortProgress::Continue(next) => port = next,
    ///         PortProgress::Enabled { speed } => break speed,
    ///         other => panic!("{other:?}"),
    ///     }
    /// };
    /// assert_eq!(speed, Speed::Full);
    /// # Ok(())
    /// # }
    /// ```
    pub const fn action(&self) -> PortAction {
        match self.stage {
            Stage::ReadStatus(_) => PortAction::Request(get_port_status(self.port)),
            Stage::Clear { pending, .. } => PortAction::Request(match self.kind {
                PortKind::Usb2 => clear_port_change(self.port, lowest_change(pending)),
                PortKind::SuperSpeed => {
                    clear_super_speed_port_change(self.port, lowest_super_speed_change(pending))
                }
            }),
            Stage::Wait { milliseconds, .. } => PortAction::Wait { milliseconds },
            Stage::WarmReset => PortAction::Request(set_port_warm_reset(self.port)),
            Stage::Reset => PortAction::Request(set_port_reset(self.port)),
            Stage::Recover { .. } => PortAction::Wait {
                milliseconds: RESET_RECOVERY_MILLISECONDS,
            },
        }
    }

    /// **Take the reply to [`PortConnection::action`]**: the bytes of a `GET_STATUS` reply,
    /// or none after a request with no data stage or a wait.
    ///
    /// # Errors
    ///
    /// [`PortConnectionError::StatusReply`] when a status reply is refused. The other variants mean
    /// the port cannot be brought up: no power, a connection that does not hold still, a reset
    /// that does not end, or one that ends with the port disabled. [`PortConnectionError`] says
    /// what state each leaves the port in.
    pub fn advance(self, reply: &[u8]) -> Result<PortProgress, PortConnectionError> {
        let (port, kind) = (self.port, self.kind);
        let next = |stage| Ok(PortProgress::Continue(PortConnection { port, kind, stage }));
        match self.stage {
            Stage::ReadStatus(phase) => {
                let status = kind.parse(reply)?;
                let pending = status.change_bits();
                if pending != 0 {
                    next(Stage::Clear {
                        pending,
                        status,
                        phase,
                    })
                } else {
                    decide(port, kind, status, phase)
                }
            }
            Stage::Clear {
                pending,
                status,
                phase,
            } => {
                let pending = pending & (pending - 1);
                if pending != 0 {
                    next(Stage::Clear {
                        pending,
                        status,
                        phase,
                    })
                } else {
                    decide(port, kind, status, phase)
                }
            }
            Stage::Wait { phase, .. } => next(Stage::ReadStatus(phase)),
            Stage::WarmReset => next(Stage::Wait {
                milliseconds: RESET_POLL_MILLISECONDS,
                phase: Phase::Warming {
                    elapsed: RESET_POLL_MILLISECONDS,
                },
            }),
            Stage::Reset => next(Stage::Wait {
                milliseconds: RESET_POLL_MILLISECONDS,
                phase: Phase::Resetting {
                    elapsed: RESET_POLL_MILLISECONDS,
                },
            }),
            Stage::Recover { speed } => Ok(PortProgress::Enabled { speed }),
        }
    }
}

/// The lowest change bit set in `pending`, which is a nonzero `wPortChange` with only the defined
/// bits 0 to 4 set.
const fn lowest_change(pending: u16) -> PortChange {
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
const fn lowest_super_speed_change(pending: u16) -> SuperSpeedPortChange {
    match pending.trailing_zeros() {
        0 => SuperSpeedPortChange::Connection,
        3 => SuperSpeedPortChange::OverCurrent,
        4 => SuperSpeedPortChange::Reset,
        5 => SuperSpeedPortChange::WarmReset,
        6 => SuperSpeedPortChange::LinkState,
        _ => SuperSpeedPortChange::ConfigurationError,
    }
}

/// What a status read means in `phase`, once its change bits are cleared.
fn decide(
    port: NonZeroU8,
    kind: PortKind,
    status: ObservedStatus,
    phase: Phase,
) -> Result<PortProgress, PortConnectionError> {
    let next = |stage| Ok(PortProgress::Continue(PortConnection { port, kind, stage }));
    let connection_changed = status.has_connection_change();
    let debounce = || {
        decide(
            port,
            kind,
            status,
            Phase::Debounce {
                elapsed: 0,
                connected: None,
            },
        )
    };
    match phase {
        Phase::Changed if !connection_changed => Ok(status.other_change()),
        Phase::Changed => debounce(),
        Phase::Debounce { elapsed, connected } => {
            if !status.is_powered() {
                return Err(PortConnectionError::NotPowered);
            }
            let now = status.is_connected();
            // The connection held still for the whole interval when this read shows what the
            // last one did and the hub saw no change between them.
            if connected == Some(now) && !connection_changed {
                if now {
                    if kind == PortKind::SuperSpeed && status.requires_warm_reset() {
                        next(Stage::WarmReset)
                    } else {
                        next(Stage::Reset)
                    }
                } else {
                    Ok(PortProgress::Empty)
                }
            } else if elapsed >= CONNECTION_DEBOUNCE_TIMEOUT_MILLISECONDS {
                Err(PortConnectionError::ConnectionUnstable)
            } else {
                next(Stage::Wait {
                    milliseconds: CONNECTION_DEBOUNCE_MILLISECONDS,
                    phase: Phase::Debounce {
                        elapsed: elapsed + CONNECTION_DEBOUNCE_MILLISECONDS,
                        connected: Some(now),
                    },
                })
            }
        }
        Phase::Warming { elapsed } => {
            if !status.is_powered() {
                return Err(PortConnectionError::NotPowered);
            }
            if !status.is_connected() {
                Ok(PortProgress::Empty)
            } else if connection_changed {
                debounce()
            } else if status.has_warm_reset_change() {
                // FreeBSD's usbd_req_warm_reset_port clears C_BH_PORT_RESET and then performs the
                // hot reset, so the plan goes on to it.
                next(Stage::Reset)
            } else if elapsed >= WARM_RESET_TIMEOUT_MILLISECONDS {
                Err(PortConnectionError::WarmResetTimedOut)
            } else {
                next(Stage::Wait {
                    milliseconds: RESET_POLL_MILLISECONDS,
                    phase: Phase::Warming {
                        elapsed: elapsed + RESET_POLL_MILLISECONDS,
                    },
                })
            }
        }
        Phase::Resetting { elapsed } => {
            if !status.is_connected() {
                Ok(PortProgress::Empty)
            } else if connection_changed {
                // A device was replugged during the reset: debounce the new connection, and reset
                // the port again if it holds still.
                debounce()
            } else if status.has_reset_change() {
                // The hub sets C_PORT_RESET when the port leaves the Resetting state for Enabled
                // (USB 2.0 section 11.24.2.7.2.5), so the plan waits for that bit alone, as
                // OpenBSD's usbd_reset_port does; the bit is cleared once read, so the plan
                // decides on this read. A hub that sets it with the port disabled has failed the
                // reset.
                match (status.is_enabled(), status.speed()) {
                    (true, Some(speed)) => next(Stage::Recover { speed }),
                    _ => Err(PortConnectionError::NotEnabled),
                }
            } else if elapsed >= RESET_TIMEOUT_MILLISECONDS {
                Err(PortConnectionError::ResetTimedOut)
            } else {
                next(Stage::Wait {
                    milliseconds: RESET_POLL_MILLISECONDS,
                    phase: Phase::Resetting {
                        elapsed: elapsed + RESET_POLL_MILLISECONDS,
                    },
                })
            }
        }
    }
}
