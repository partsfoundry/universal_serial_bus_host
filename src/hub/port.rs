//! The USB 2.0 port status layout.
//!
//! A hub's `wPortStatus` is not one word read the same way at every speed: bit 9 is
//! `PORT_LOW_SPEED` in USB 2.0 Table 11-21 and Port Power in USB 3.2 Table 10-13, and bits 8:5
//! are the link state in the second. So each layout has a type of its own, [`HighSpeedPort`] and
//! [`super::SuperSpeedPort`], and the four bits both tables define alike are asked through
//! [`Port`].

use crate::descriptor::Speed;

use super::{StatusReplyError, status_words};

/// `wPortStatus` bit 0, Current Connect Status (USB 2.0 Table 11-21).
pub(crate) const PORT_CONNECTION: u16 = 1 << 0;
/// `wPortStatus` bit 1, Port Enabled/Disabled (USB 2.0 Table 11-21).
pub(crate) const PORT_ENABLE: u16 = 1 << 1;
/// `wPortStatus` bit 2, Suspend (USB 2.0 Table 11-21).
pub(crate) const PORT_SUSPEND: u16 = 1 << 2;
/// `wPortStatus` bit 3, Over-current (USB 2.0 Table 11-21).
pub(crate) const PORT_OVER_CURRENT: u16 = 1 << 3;
/// `wPortStatus` bit 4, Reset (USB 2.0 Table 11-21).
pub(crate) const PORT_RESET: u16 = 1 << 4;
/// `wPortStatus` bit 8, Port Power (USB 2.0 Table 11-21).
pub(crate) const PORT_POWER: u16 = 1 << 8;
/// `wPortStatus` bit 9, Low-Speed Device Attached (USB 2.0 Table 11-21).
pub(crate) const PORT_LOW_SPEED: u16 = 1 << 9;
/// `wPortStatus` bit 10, High-speed Device Attached (USB 2.0 Table 11-21).
pub(crate) const PORT_HIGH_SPEED: u16 = 1 << 10;
/// `wPortStatus` bit 11, Port Test Mode (USB 2.0 Table 11-21).
pub(crate) const PORT_TEST: u16 = 1 << 11;
/// `wPortStatus` bit 12, Port Indicator Control (USB 2.0 Table 11-21).
pub(crate) const PORT_INDICATOR: u16 = 1 << 12;
/// The `wPortStatus` bits USB 2.0 Table 11-21 defines: 0 to 4 and 8 to 12. Bits 5 to 7 and 13 to
/// 15 are reserved.
pub(crate) const PORT_STATUS_DEFINED: u16 = 0x1f1f;
/// The `wPortChange` bits USB 2.0 Table 11-22 defines: 0 to 4. Bits 5 to 15 are reserved.
pub(crate) const PORT_CHANGE_DEFINED: u16 = 0x001f;

/// **The four questions both port status layouts answer**, and the status word they are read
/// from (USB 2.0 Table 11-21 and USB 3.2 Table 10-13).
///
/// Each of the four is speed independent, and the argument is per bit and not per type: connected
/// is bit 0 in both tables (Current Connect Status), enabled is bit 1 in both (Port
/// Enabled/Disabled, which a USB 3 hub clears with the reason in the link state), over-current is
/// bit 3 in both, and reset is bit 4 in both, where it clears with its change bit set when the
/// reset ends. Those are exactly the bits the two status masks share.
///
/// What is deliberately not here: `is_powered` (bit 8 in USB 2.0, bit 9 in USB 3), `is_suspended`
/// (bit 2 against [`LinkState::U3`](super::LinkState::U3)), `speed` (three fields against a constant),
/// `is_in_test_mode`, `is_indicator_set_by_host` and `link_state`, which one layout has no
/// question for, and `has_changed` and `changes`, whose argument and item types differ by family.
/// The trait carries questions; clearing a change and reading a change stay with the family.
///
/// The trait is not sealed: `status_word` is the only thing an implementor supplies, and the four
/// answers are then the two tables' bits, which is correct for any `wPortStatus`. It is object
/// safe, so a mixed-speed host holds a port of each speed in one collection and asks them the
/// same four questions once.
pub trait Port {
    /// `wPortStatus` as the hub sent it.
    #[doc(alias = "wPortStatus")]
    fn status_word(&self) -> u16;

    /// Whether a device is plugged into the port (Current Connect Status, bit 0 of both tables).
    fn is_connected(&self) -> bool {
        self.status_word() & PORT_CONNECTION != 0
    }

    /// Whether the port is enabled and carries traffic (Port Enabled/Disabled, bit 1 of both
    /// tables). A USB 3 port the hub disabled shows it clear with the reason in the link state.
    fn is_enabled(&self) -> bool {
        self.status_word() & PORT_ENABLE != 0
    }

    /// Whether the port is over its current limit (Over-current, bit 3 of both tables). A hub
    /// that reports over-current only globally leaves it clear.
    fn is_over_current(&self) -> bool {
        self.status_word() & PORT_OVER_CURRENT != 0
    }

    /// Whether the port is being reset (Reset, bit 4 of both tables). The bit clears, and the
    /// reset change is set, when the reset finishes.
    fn is_resetting(&self) -> bool {
        self.status_word() & PORT_RESET != 0
    }
}

/// **A change bit of a port** (USB 2.0 Table 11-22): each stays set until the host clears it with
/// [`clear_port_change`](super::clear_port_change). A later release may add a change, such as `C_PORT_L1` from the Link
/// Power Management addendum to USB 2.0, so a `match` on it ends in a wildcard arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum PortChange {
    /// `C_PORT_CONNECTION`, bit 0: a device was plugged in or unplugged.
    Connection,
    /// `C_PORT_ENABLE`, bit 1: the hub disabled the port because of an error on it (USB 2.0
    /// section 11.24.2.7.2.2). Enabling a port, or disabling it with [`clear_port_enable`](super::clear_port_enable), does
    /// not report this.
    Enable,
    /// `C_PORT_SUSPEND`, bit 2: the device finished resuming.
    Suspend,
    /// `C_PORT_OVER_CURRENT`, bit 3: the port's over-current state changed.
    OverCurrent,
    /// `C_PORT_RESET`, bit 4: the port finished its reset.
    Reset,
}

impl PortChange {
    /// Every change this release reads, in bit order, for [`HighSpeedPort::changes`].
    pub(crate) const DEFINED: [PortChange; 5] = [
        PortChange::Connection,
        PortChange::Enable,
        PortChange::Suspend,
        PortChange::OverCurrent,
        PortChange::Reset,
    ];

    /// The change's bit in `wPortChange` (USB 2.0 Table 11-22).
    pub(crate) const fn bit(self) -> u16 {
        match self {
            PortChange::Connection => 0x0001,
            PortChange::Enable => 0x0002,
            PortChange::Suspend => 0x0004,
            PortChange::OverCurrent => 0x0008,
            PortChange::Reset => 0x0010,
        }
    }

    /// The feature selector that clears it (USB 2.0 Table 11-17), each named rather than counted
    /// from the bit: the selectors run 16 to 20 for these five, and `C_PORT_L1`, bit 5 of
    /// `wPortChange` once that change is read, takes selector 23, past the two selectors
    /// `PORT_TEST` and `PORT_INDICATOR` hold.
    pub(crate) const fn selector(self) -> u16 {
        match self {
            PortChange::Connection => 16,
            PortChange::Enable => 17,
            PortChange::Suspend => 18,
            PortChange::OverCurrent => 19,
            PortChange::Reset => 20,
        }
    }
}

/// **A port's status and changes at USB 2.0 speeds**, the reply to [`get_port_status`](super::get_port_status) (USB 2.0
/// section 11.24.2.7, Tables 11-21 and 11-22). Only [`HighSpeedPort::parse`] builds one, so no
/// reserved bit is set.
///
/// It is named for its hub's generation, as USB 2.0 section 11.23.1 names a "high-speed hub", and
/// not for the device on the port: [`HighSpeedPort::speed`] answers [`Speed::Low`],
/// [`Speed::Full`] or [`Speed::High`].
///
/// Bits 0, 1, 3 and 4 are defined in both port status tables, so a word legal in both layouts
/// cannot be attributed to one of them by its bytes: the type the caller named is the guarantee.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HighSpeedPort {
    /// `wPortStatus`.
    status: u16,
    /// `wPortChange`.
    change: u16,
}

impl HighSpeedPort {
    /// Parse the four bytes of a `GET_STATUS` reply for a port of a USB 2.0 hub. A longer buffer is
    /// accepted and its tail ignored.
    ///
    /// The words are read against USB 2.0 Table 11-21 for `wPortStatus` and Table 11-22 for
    /// `wPortChange`: bit 0 is `PORT_CONNECTION`, 1 `PORT_ENABLE`, 2 `PORT_SUSPEND`, 3
    /// `PORT_OVER_CURRENT`, 4 `PORT_RESET`, 8 `PORT_POWER`, 9 `PORT_LOW_SPEED`, 10
    /// `PORT_HIGH_SPEED`, 11 `PORT_TEST` and 12 `PORT_INDICATOR`, and bits 5 to 7 and 13 to 15 are
    /// reserved.
    ///
    /// # Errors
    ///
    /// [`StatusReplyError::Truncated`] when `bytes` holds fewer than [`STATUS_REPLY_BYTES`](super::STATUS_REPLY_BYTES) bytes,
    /// and [`StatusReplyError::ReservedBits`] when `wPortStatus` sets bit 5, 6, 7, 13, 14 or 15, or
    /// `wPortChange` sets a bit above 4.
    ///
    /// # Examples
    ///
    /// QEMU's `usb-hub` just after a keyboard was plugged into a powered port:
    ///
    /// ```
    /// use universal_serial_bus_host::hub::{HighSpeedPort, Port, PortChange, StatusReplyError};
    ///
    /// # fn main() -> Result<(), StatusReplyError> {
    /// let port = HighSpeedPort::parse(&[0x01, 0x01, 0x01, 0x00])?;
    /// assert!(port.is_connected() && port.is_powered() && !port.is_enabled());
    /// assert!(port.has_changed(PortChange::Connection));
    /// # Ok(())
    /// # }
    /// ```
    pub fn parse(bytes: &[u8]) -> Result<HighSpeedPort, StatusReplyError> {
        let (status, change) = status_words(bytes, PORT_STATUS_DEFINED, PORT_CHANGE_DEFINED)?;
        Ok(HighSpeedPort { status, change })
    }

    /// Whether the port is suspended, or resuming (bit 2).
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::hub::HighSpeedPort;
    ///
    /// assert!(HighSpeedPort::parse(&[0x07, 0x01, 0, 0]).unwrap().is_suspended());
    /// ```
    pub const fn is_suspended(&self) -> bool {
        self.status & PORT_SUSPEND != 0
    }

    /// Whether the port is powered (Port Power, bit 8). A hub without power switching reports
    /// every port powered.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::hub::HighSpeedPort;
    ///
    /// assert!(HighSpeedPort::parse(&[0x00, 0x01, 0, 0]).unwrap().is_powered());
    /// ```
    pub const fn is_powered(&self) -> bool {
        self.status & PORT_POWER != 0
    }

    /// The speed of the device on the port: low speed when bit 9 is set, else high speed when bit
    /// 10 is set, else full speed (USB 2.0 Table 11-21). `None` when no device is connected, since
    /// then neither bit means anything. A low-speed or full-speed device behind a high-speed hub
    /// is reached through the hub's transaction translator.
    ///
    /// # Errors
    ///
    /// `None` when no device is connected.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::descriptor::Speed;
    /// use universal_serial_bus_host::hub::HighSpeedPort;
    ///
    /// assert_eq!(HighSpeedPort::parse(&[0x03, 0x01, 0, 0]).unwrap().speed(), Some(Speed::Full));
    /// assert_eq!(HighSpeedPort::parse(&[0x03, 0x03, 0, 0]).unwrap().speed(), Some(Speed::Low));
    /// assert_eq!(HighSpeedPort::parse(&[0x03, 0x05, 0, 0]).unwrap().speed(), Some(Speed::High));
    /// assert_eq!(HighSpeedPort::parse(&[0x00, 0x01, 0, 0]).unwrap().speed(), None);
    /// ```
    pub const fn speed(&self) -> Option<Speed> {
        if self.status & PORT_CONNECTION == 0 {
            None
        } else if self.status & PORT_LOW_SPEED != 0 {
            Some(Speed::Low)
        } else if self.status & PORT_HIGH_SPEED != 0 {
            Some(Speed::High)
        } else {
            Some(Speed::Full)
        }
    }

    /// Whether the port is in a test mode (Port Test Mode, bit 11).
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::hub::HighSpeedPort;
    ///
    /// assert!(HighSpeedPort::parse(&[0x00, 0x09, 0, 0]).unwrap().is_in_test_mode());
    /// ```
    pub const fn is_in_test_mode(&self) -> bool {
        self.status & PORT_TEST != 0
    }

    /// Whether the host sets the port's indicator light, rather than the hub showing its default
    /// colors (Port Indicator Control, bit 12).
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::hub::HighSpeedPort;
    ///
    /// assert!(HighSpeedPort::parse(&[0x00, 0x11, 0, 0]).unwrap().is_indicator_set_by_host());
    /// ```
    pub const fn is_indicator_set_by_host(&self) -> bool {
        self.status & PORT_INDICATOR != 0
    }

    /// Whether `change` is set in `wPortChange`.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::hub::{HighSpeedPort, PortChange};
    ///
    /// let port = HighSpeedPort::parse(&[0x03, 0x01, 0x12, 0x00]).unwrap();
    /// assert!(port.has_changed(PortChange::Reset));
    /// assert!(!port.has_changed(PortChange::Connection));
    /// ```
    pub const fn has_changed(&self, change: PortChange) -> bool {
        self.change & change.bit() != 0
    }

    /// Every change set in `wPortChange`, in bit order. A host clears each with
    /// [`clear_port_change`](super::clear_port_change) once it has acted on it.
    ///
    /// # Examples
    ///
    /// QEMU's `usb-hub` after a keyboard was unplugged from an enabled port:
    ///
    /// ```
    /// use universal_serial_bus_host::hub::{HighSpeedPort, PortChange};
    ///
    /// let port = HighSpeedPort::parse(&[0x00, 0x01, 0x03, 0x00]).unwrap();
    /// let mut changes = port.changes();
    /// assert_eq!(changes.next(), Some(PortChange::Connection));
    /// assert_eq!(changes.next(), Some(PortChange::Enable));
    /// assert_eq!(changes.next(), None);
    /// ```
    pub fn changes(&self) -> impl Iterator<Item = PortChange> + use<> {
        let port = *self;
        PortChange::DEFINED
            .into_iter()
            .filter(move |change| port.has_changed(*change))
    }

    /// The whole change word, `wPortChange`, as the hub sent it. No reserved bit is set.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::hub::HighSpeedPort;
    ///
    /// assert_eq!(HighSpeedPort::parse(&[0x03, 0x01, 0x10, 0x00]).unwrap().change_word(), 0x0010);
    /// ```
    #[doc(alias = "wPortChange")]
    pub const fn change_word(&self) -> u16 {
        self.change
    }
}

/// A USB 2.0 port answers the four shared questions from its own `wPortStatus`.
impl Port for HighSpeedPort {
    fn status_word(&self) -> u16 {
        self.status
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hub::SuperSpeedPort;

    /// **One collection holds a port of each speed, and the trait answers the same four
    /// questions of both.** This is also the compile-time check that [`Port`] is object safe.
    #[test]
    fn a_mixed_speed_iteration_asks_both_types_the_same_four_questions() {
        // Connected, enabled, over-current and resetting: the four bits both tables define.
        let high_speed = HighSpeedPort::parse(&[0x1b, 0x00, 0x00, 0x00]).unwrap();
        let super_speed = SuperSpeedPort::parse(&[0x1b, 0x00, 0x00, 0x00]).unwrap();
        let ports: [&dyn Port; 2] = [&high_speed, &super_speed];
        for port in ports {
            assert_eq!(port.status_word(), 0x001b);
            assert!(
                port.is_connected()
                    && port.is_enabled()
                    && port.is_over_current()
                    && port.is_resetting()
            );
        }
    }
}
