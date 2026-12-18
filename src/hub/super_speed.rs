//! The USB 3 hub descriptor's port statuses, link states and requests.

use super::port::sealed;
use super::port_connection::lowest_super_speed_change;
use super::*;
use super::{PORT_CONNECTION, PORT_ENABLE, PORT_OVER_CURRENT, PORT_RESET};

/// **The link state of a USB 3 port**, `wPortStatus` bits 8:5 (USB 3.2 Table 10-13). The states
/// replace the USB 2.0 suspend bit: a suspended port is in [`LinkState::U3`], and a port resumes
/// when it returns to [`LinkState::U0`].
///
/// A later release may add a state, so a `match` on it ends in a wildcard arm.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum LinkState {
    /// U0: the link is enabled and carries traffic.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    U0,
    /// U1: a low-power state the link enters on its own.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    U1,
    /// U2: a deeper low-power state the link enters on its own.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    U2,
    /// U3: the link is suspended.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    U3,
    /// eSS.Disabled: the port is disabled.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "eSS.Disabled")]
    Disabled,
    /// Rx.Detect: the port looks for a receiver on the link.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "Rx.Detect")]
    ReceiveDetect,
    /// eSS.Inactive: the link failed to train and needs a warm reset.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "eSS.Inactive")]
    Inactive,
    /// Polling: the link is training.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Polling,
    /// Recovery: the link is recovering.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Recovery,
    /// Hot Reset: the port is in a hot reset.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    HotReset,
    /// Compliance Mode: the port is in the compliance test mode.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    ComplianceMode,
    /// Loopback: the port is in the loopback test mode.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Loopback,
}

impl LinkState {
    /// The state's four bits, `wPortStatus` bits 8:5 (USB 3.2 Table 10-13).
    pub(crate) const fn code(self) -> u8 {
        match self {
            LinkState::U0 => 0,
            LinkState::U1 => 1,
            LinkState::U2 => 2,
            LinkState::U3 => 3,
            LinkState::Disabled => 4,
            LinkState::ReceiveDetect => 5,
            LinkState::Inactive => 6,
            LinkState::Polling => 7,
            LinkState::Recovery => 8,
            LinkState::HotReset => 9,
            LinkState::ComplianceMode => 10,
            LinkState::Loopback => 11,
        }
    }

    /// The state a four-bit field names, or `None` for the reserved states 12 to 15.
    pub(crate) const fn from_code(code: u8) -> Option<LinkState> {
        Some(match code {
            0 => LinkState::U0,
            1 => LinkState::U1,
            2 => LinkState::U2,
            3 => LinkState::U3,
            4 => LinkState::Disabled,
            5 => LinkState::ReceiveDetect,
            6 => LinkState::Inactive,
            7 => LinkState::Polling,
            8 => LinkState::Recovery,
            9 => LinkState::HotReset,
            10 => LinkState::ComplianceMode,
            11 => LinkState::Loopback,
            _ => return None,
        })
    }

    /// Whether the link is suspended (U3).
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn is_suspended(self) -> bool {
        matches!(self, LinkState::U3)
    }

    /// Whether a port in this state needs a warm reset before a hot reset: U3, the inactive state,
    /// Compliance Mode or Loopback, as FreeBSD's `usbd_req_warm_reset_port` reads the state
    /// (`sys/dev/usb/usb_request.c`).
    pub(crate) const fn requires_warm_reset(self) -> bool {
        matches!(
            self,
            LinkState::U3 | LinkState::Inactive | LinkState::ComplianceMode | LinkState::Loopback
        )
    }
}

/// **A change bit of a USB 3 port** (USB 3.2 Table 10-14): each stays set until the host clears
/// it with [`clear_super_speed_port_change`]. A later release may add a change, so a `match` on it
/// ends in a wildcard arm.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum SuperSpeedPortChange {
    /// `C_PORT_CONNECTION`, bit 0: a device was plugged in or unplugged.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Connection,
    /// `C_PORT_OVER_CURRENT`, bit 3: the port's over-current state changed.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    OverCurrent,
    /// `C_PORT_RESET`, bit 4: the port finished its reset.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Reset,
    /// `C_BH_PORT_RESET`, bit 5: the port finished a warm reset.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "C_BH_PORT_RESET")]
    WarmReset,
    /// `C_PORT_LINK_STATE`, bit 6: the link entered another state, such as U3, Recovery or
    /// the inactive state.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    LinkState,
    /// `C_PORT_CONFIG_ERROR`, bit 7: the port met a configuration error.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "C_PORT_CONFIG_ERROR")]
    ConfigurationError,
}

impl SuperSpeedPortChange {
    /// Every change this release reads, in bit order, for
    /// [`SuperSpeedPort::changes`].
    pub(crate) const DEFINED: [SuperSpeedPortChange; 6] = [
        SuperSpeedPortChange::Connection,
        SuperSpeedPortChange::OverCurrent,
        SuperSpeedPortChange::Reset,
        SuperSpeedPortChange::WarmReset,
        SuperSpeedPortChange::LinkState,
        SuperSpeedPortChange::ConfigurationError,
    ];

    /// The change's bit in `wPortChange` (USB 3.2 Table 10-14).
    pub(crate) const fn bit(self) -> u16 {
        match self {
            SuperSpeedPortChange::Connection => 0x0001,
            SuperSpeedPortChange::OverCurrent => 0x0008,
            SuperSpeedPortChange::Reset => 0x0010,
            SuperSpeedPortChange::WarmReset => 0x0020,
            SuperSpeedPortChange::LinkState => 0x0040,
            SuperSpeedPortChange::ConfigurationError => 0x0080,
        }
    }

    /// The feature selector that clears it (USB 3.2 Table 10-9).
    const fn selector(self) -> u16 {
        match self {
            SuperSpeedPortChange::Connection => 16,
            SuperSpeedPortChange::OverCurrent => 19,
            SuperSpeedPortChange::Reset => 20,
            SuperSpeedPortChange::WarmReset => 29,
            SuperSpeedPortChange::LinkState => 25,
            SuperSpeedPortChange::ConfigurationError => 26,
        }
    }
}

/// **A USB 3 port's status and changes**, the reply to [`get_port_status`] (USB 3.2 section
/// 10.16.2.6, Tables 10-13 and 10-14). Only [`SuperSpeedPort::parse`] builds one, so no reserved
/// bit is set.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SuperSpeedPort {
    /// `wPortStatus`.
    status: u16,
    /// `wPortChange`.
    change: u16,
}

impl SuperSpeedPort {
    /// Parse the four bytes of a `GET_STATUS` reply for a USB 3 port. A longer buffer is accepted
    /// and its tail ignored.
    ///
    /// `wPortStatus` is USB 3.2 Table 10-13 and `wPortChange` Table 10-14: bit 0 is connection, 1
    /// enable, 3 over-current and 4 reset, 8:5 the link state, 9 power, and 12:10 `PORT_SPEED`,
    /// whose one defined value is 0, with bits 13 to 15 reserved. The change word's bits 5, 6 and
    /// 7 are the warm-reset, link-state and configuration-error changes. Bits 0, 1, 3 and 4 are
    /// defined in the USB 2.0 layout too, so a word legal in both cannot be attributed by its
    /// bytes: the type the caller named is the guarantee.
    ///
    /// # Errors
    ///
    /// [`StatusReplyError::Truncated`] when `bytes` holds fewer than [`STATUS_REPLY_BYTES`] bytes,
    /// [`StatusReplyError::ReservedBits`] when `wPortStatus` sets the reserved bit 2 or a bit above
    /// 9 (bits 12:10, `PORT_SPEED`, have no defined value but 0, and bits 13 to 15 are reserved), or
    /// `wPortChange` sets the reserved bit 1 or 2 or a bit above 7, and
    /// [`StatusReplyError::ReservedLinkState`] when bits 8:5 hold 12 to 15.
    ///
    /// # Examples
    ///
    /// Port 4 of a four-port hub, with a device connected and enabled in U0 (USB 3.2 Table 10-13):
    ///
    /// ```
    /// use universal_serial_bus_host::hub::{LinkState, SuperSpeedPort};
    ///
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let port = SuperSpeedPort::parse(&[0x03, 0x02, 0, 0])?;
    /// assert!(port.is_connected() && port.is_enabled() && port.is_powered());
    /// assert_eq!(port.link_state(), LinkState::U0);
    /// # Ok(())
    /// # }
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn parse(bytes: &[u8]) -> Result<SuperSpeedPort, StatusReplyError> {
        let (status, change) = status_words(
            bytes,
            SUPER_SPEED_PORT_STATUS_DEFINED,
            SUPER_SPEED_PORT_CHANGE_DEFINED,
        )?;
        let code = ((status & SUPER_SPEED_PORT_LINK_STATE) >> 5) as u8;
        if LinkState::from_code(code).is_none() {
            return Err(StatusReplyError::ReservedLinkState { link_state: code });
        }
        Ok(SuperSpeedPort { status, change })
    }

    /// Whether a device is plugged into the port (Current Connect Status, bit 0).
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub const fn is_connected(&self) -> bool {
        self.status & PORT_CONNECTION != 0
    }

    /// Whether the port is enabled and carries traffic (bit 1).
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub const fn is_enabled(&self) -> bool {
        self.status & PORT_ENABLE != 0
    }

    /// Whether the port is over its current limit (bit 3).
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub const fn is_over_current(&self) -> bool {
        self.status & PORT_OVER_CURRENT != 0
    }

    /// Whether the port is being reset (bit 4). The bit clears, and
    /// [`SuperSpeedPortChange::Reset`] is set, when the reset finishes.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub const fn is_resetting(&self) -> bool {
        self.status & PORT_RESET != 0
    }

    /// Whether the port is powered (Port Power, bit 9).
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub const fn is_powered(&self) -> bool {
        self.status & SUPER_SPEED_PORT_POWER != 0
    }

    /// The link state, `wPortStatus` bits 8:5 (USB 3.2 Table 10-13).
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub const fn link_state(&self) -> LinkState {
        match LinkState::from_code(((self.status & SUPER_SPEED_PORT_LINK_STATE) >> 5) as u8) {
            Some(state) => state,
            // `parse` refuses the reserved states, so a constructed value never holds one.
            None => LinkState::U0,
        }
    }

    /// Whether the link is suspended, which for a USB 3 port is [`LinkState::U3`].
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub const fn is_suspended(&self) -> bool {
        self.link_state().is_suspended()
    }

    /// The speed of the device on the port: `Super` when the port is enabled, since every USB 3
    /// speed enumerates as [`Speed::Super`]. `None` when no enabled device is connected.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub const fn speed(&self) -> Option<Speed> {
        if self.is_connected() && self.is_enabled() {
            Some(Speed::Super)
        } else {
            None
        }
    }

    /// Whether `change` is set in `wPortChange`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub const fn has_changed(&self, change: SuperSpeedPortChange) -> bool {
        self.change & change.bit() != 0
    }

    /// Every change set in `wPortChange`, in bit order. A host clears each with
    /// [`clear_super_speed_port_change`] once it has acted on it.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn changes(&self) -> impl Iterator<Item = SuperSpeedPortChange> + use<> {
        let port = *self;
        SuperSpeedPortChange::DEFINED
            .into_iter()
            .filter(move |change| port.has_changed(*change))
    }

    /// The whole status word, `wPortStatus`, as the hub sent it. No reserved bit is set.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "wPortStatus")]
    pub const fn status_word(&self) -> u16 {
        self.status
    }

    /// The whole change word, `wPortChange`, as the hub sent it. No reserved bit is set.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "wPortChange")]
    pub const fn change_word(&self) -> u16 {
        self.change
    }
}

/// Each answer is the inherent `const fn` of the same name, exactly as on [`HighSpeedPort`], so the
/// four bits have one expression each and a caller holding a concrete USB 3 status writes what it
/// wrote before the trait existed.
impl Port for SuperSpeedPort {
    fn status_word(&self) -> u16 {
        SuperSpeedPort::status_word(self)
    }

    fn is_connected(&self) -> bool {
        SuperSpeedPort::is_connected(self)
    }

    fn is_enabled(&self) -> bool {
        SuperSpeedPort::is_enabled(self)
    }

    fn is_over_current(&self) -> bool {
        SuperSpeedPort::is_over_current(self)
    }

    fn is_resetting(&self) -> bool {
        SuperSpeedPort::is_resetting(self)
    }
}

impl sealed::Sealed for SuperSpeedPort {}

/// Each answer is the inherent `const fn` or the inherent method of the same name, exactly as on
/// [`HighSpeedPort`], so a bit has one expression and the layout hook adds no second reading of
/// it. The two warm-reset hooks are this layout's own: a link in U3, the inactive state,
/// Compliance Mode or Loopback is warmed before the hot reset.
impl PortStatusLayout for SuperSpeedPort {
    type Progress = SuperSpeedPortProgress;
    const CHANGE_MASK: u16 = SUPER_SPEED_PORT_CHANGE_DEFINED;

    fn parse(reply: &[u8]) -> Result<SuperSpeedPort, StatusReplyError> {
        SuperSpeedPort::parse(reply)
    }

    fn is_powered(self) -> bool {
        SuperSpeedPort::is_powered(&self)
    }

    fn speed(self) -> Option<Speed> {
        SuperSpeedPort::speed(&self)
    }

    fn change_bits(self) -> u16 {
        SuperSpeedPort::change_word(&self)
    }

    fn has_warm_reset_change(self) -> bool {
        self.has_changed(SuperSpeedPortChange::WarmReset)
    }

    fn requires_warm_reset(self) -> bool {
        self.link_state().requires_warm_reset()
    }

    fn clear_request(port: NonZeroU8, pending: u16) -> SetupPacket {
        clear_super_speed_port_change(port, lowest_super_speed_change(pending))
    }
}

/// **`GetHubDescriptor` of a USB 3 hub, at most `length_bytes` bytes** (USB 3.2 section
/// 10.16.2.3): the same class request as [`get_hub_descriptor`], with the USB 3 hub descriptor's
/// type in `wValue`. [`SUPER_SPEED_HUB_DESCRIPTOR_BYTES`] holds the descriptor of any USB 3 hub.
///
/// # Examples
///
/// ```
/// use universal_serial_bus_host::hub::{SUPER_SPEED_HUB_DESCRIPTOR_BYTES, get_super_speed_hub_descriptor};
///
/// assert_eq!(
///     get_super_speed_hub_descriptor(SUPER_SPEED_HUB_DESCRIPTOR_BYTES as u16).to_le_bytes(),
///     [0xa0, 6, 0, 0x2a, 0, 0, 12, 0]
/// );
/// ```
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "GetHubDescriptor")]
pub const fn get_super_speed_hub_descriptor(length_bytes: u16) -> SetupPacket {
    SetupPacket {
        request_type: to_hub(Direction::DeviceToHost),
        request: GET_DESCRIPTOR,
        value: (SUPER_SPEED_HUB_DESCRIPTOR_TYPE as u16) << 8,
        index: 0,
        length_bytes,
    }
}

/// **`SetPortFeature(PORT_LINK_STATE)` on a USB 3 `port`** (USB 3.2 section 10.16.2.10): asks
/// the hub to drive the link into `state`. The state goes in the high byte of `wIndex`: U3
/// suspends the port, and U0 starts a resume from U3. [`LinkState::Disabled`] disables the port
/// and is valid at all times; [`LinkState::ReceiveDetect`] is valid only on a port so disabled, and
/// returns it to looking for a device. [`LinkState::ComplianceMode`] is valid only while the port
/// is disconnected, and this builder does not check the port's state, so the caller does.
///
/// The request can set link state values 0, 1, 2, 3, 4, 5 and 10 only, and a hub answers a Request
/// Error for any other value in the high byte of `wIndex` (USB 3.2 section 10.16.2.10, page 454).
/// So this builder answers `None` for [`LinkState::Inactive`], [`LinkState::Polling`],
/// [`LinkState::Recovery`], [`LinkState::HotReset`] and [`LinkState::Loopback`], and `Some` for
/// the seven states it may ask for.
///
/// # Examples
///
/// A host suspending port 2, then resuming it:
///
/// ```
/// use core::num::NonZeroU8;
/// use universal_serial_bus_host::hub::{LinkState, set_port_link_state};
///
/// let port = NonZeroU8::new(2).unwrap();
/// assert_eq!(
///     set_port_link_state(port, LinkState::U3).unwrap().to_le_bytes(),
///     [0x23, 3, 5, 0, 2, 3, 0, 0]
/// );
/// assert_eq!(
///     set_port_link_state(port, LinkState::U0).unwrap().to_le_bytes(),
///     [0x23, 3, 5, 0, 2, 0, 0, 0]
/// );
/// ```
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "SetPortFeature")]
#[doc(alias = "PORT_LINK_STATE")]
pub const fn set_port_link_state(port: NonZeroU8, state: LinkState) -> Option<SetupPacket> {
    let settable = matches!(
        state,
        LinkState::U0
            | LinkState::U1
            | LinkState::U2
            | LinkState::U3
            | LinkState::Disabled
            | LinkState::ReceiveDetect
            | LinkState::ComplianceMode
    );
    if !settable {
        return None;
    }
    Some(SetupPacket {
        request_type: to_port(Direction::HostToDevice),
        request: SET_FEATURE,
        value: PORT_LINK_STATE_SELECTOR,
        index: (port.get() as u16) + ((state.code() as u16) << 8),
        length_bytes: 0,
    })
}

/// **`SetPortFeature(BH_PORT_RESET)` on a USB 3 `port`** (USB 3.2 section 10.16.2.10): starts a
/// warm reset. The hub ends it, sets [`SuperSpeedPortChange::WarmReset`] and retrains the link.
/// U3, the inactive state, Compliance Mode and Loopback need one before a hot reset
/// ([`set_port_reset`]).
///
/// # Examples
///
/// ```
/// use core::num::NonZeroU8;
/// use universal_serial_bus_host::hub::set_port_warm_reset;
///
/// let port = NonZeroU8::new(2).unwrap();
/// assert_eq!(set_port_warm_reset(port).to_le_bytes(), [0x23, 3, 28, 0, 2, 0, 0, 0]);
/// ```
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "SetPortFeature")]
#[doc(alias = "BH_PORT_RESET")]
pub const fn set_port_warm_reset(port: NonZeroU8) -> SetupPacket {
    set_port_feature(port, WARM_PORT_RESET_SELECTOR)
}

/// **`ClearPortFeature` of a USB 3 change bit on `port`** (USB 3.2 section 10.16.2.2):
/// acknowledges `change`, so the hub stops reporting it.
///
/// # Examples
///
/// Acknowledge port 3's link-state change:
///
/// ```
/// use core::num::NonZeroU8;
/// use universal_serial_bus_host::hub::{SuperSpeedPortChange, clear_super_speed_port_change};
///
/// let port = NonZeroU8::new(3).unwrap();
/// assert_eq!(
///     clear_super_speed_port_change(port, SuperSpeedPortChange::LinkState).to_le_bytes(),
///     [0x23, 1, 25, 0, 3, 0, 0, 0]
/// );
/// ```
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "ClearPortFeature")]
pub const fn clear_super_speed_port_change(
    port: NonZeroU8,
    change: SuperSpeedPortChange,
) -> SetupPacket {
    clear_port_feature(port, change.selector())
}
