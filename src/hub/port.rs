//! The USB 2.0 port status layout and the change bits that go with it.
//!
//! A hub's `wPortStatus` word does not mean the same thing at every speed. Bit 9 is the low-speed
//! bit of a USB 2.0 port (USB 2.0 Table 11-21) and Port Power of a USB 3 port (USB 3.2 Table
//! 10-13), and bits 8:5 hold the USB 3 link state. One type per layout is what makes that
//! difference a compile-time fact: this module holds [`HighSpeedPort`], the USB 2.0 layout, and
//! `super_speed` holds the USB 3 one.
//!
//! [`Port`] carries the four questions both layouts answer, because the two tables define the bits
//! they read alike: connected at bit 0, enabled at 1, over-current at 3 and reset at 4. The
//! questions whose bit moves with the speed, and the ones only one layout asks, stay with the type
//! that asks them.

use super::port_connection::lowest_change;
use super::*;

/// **The questions both port status layouts answer**, from the four bits USB 2.0 Table 11-21 and
/// USB 3.2 Table 10-13 define alike: connected at bit 0, enabled at bit 1, over-current at bit 3
/// and reset at bit 4.
///
/// What is not here, and why: power sits at bit 8 in USB 2.0 and bit 9 in USB 3, speed and suspend
/// are three fields against a constant, and the test mode, the indicator and the link state are one
/// layout's own questions. Clearing or reading a change stays with the family too, since the
/// argument and the item type differ by layout.
///
/// The trait is object safe, because a host that holds a port of each speed in one collection
/// reaches the four through one `&dyn Port`: no method is generic, and the trait has no associated
/// constant. It is not sealed: `status_word` is all an implementor supplies, and the four answers
/// are then the two tables' bits, which is true of any `wPortStatus`.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub trait Port {
    /// `wPortStatus` as the hub sent it (`status_word`, USB 2.0 Table 11-21).
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "wPortStatus")]
    fn status_word(&self) -> u16;

    /// Whether a device is plugged into the port (Current Connect Status, bit 0).
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    fn is_connected(&self) -> bool {
        self.status_word() & PORT_CONNECTION != 0
    }

    /// Whether the port is enabled and carries traffic (bit 1). A USB 3 port the hub disabled
    /// shows it clear with the reason in the link state.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    fn is_enabled(&self) -> bool {
        self.status_word() & PORT_ENABLE != 0
    }

    /// Whether the port is over its current limit (bit 3).
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    fn is_over_current(&self) -> bool {
        self.status_word() & PORT_OVER_CURRENT != 0
    }

    /// Whether the port is being reset (bit 4). In both layouts the bit clears, with the change bit
    /// set, when the reset ends.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    fn is_resetting(&self) -> bool {
        self.status_word() & PORT_RESET != 0
    }
}

/// **How one port status layout parses its words and reads the bits only it defines**, for the
/// port plan that is generic over it.
///
/// Each implementation is a table of one-line calls into that type's own inherent methods, so a
/// bit has one expression in the crate: `parse`, `is_powered`, `speed` and `change_bits` have one
/// body each, and [`HighSpeedPort::is_powered`] and [`SuperSpeedPort::is_powered`] stay the
/// only place either layout reads its power bit.
///
/// The trait is sealed, and only [`HighSpeedPort`] and [`SuperSpeedPort`] implement it. That is
/// what makes the plan's four provided steps total over a closed set of layouts: a layout this
/// crate cannot name cannot be handed to a plan.
///
/// [`Speed`] and the change word differ by layout, so `speed` and `change_bits` are here and not
/// on [`Port`]: the speed bits are three fields in USB 2.0 and a constant in USB 3, and a change
/// is read and cleared through the layout the port has. `has_warm_reset_change` and
/// `requires_warm_reset` answer `false` for a layout with no warm reset, which is USB 2.0's.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub trait PortStatusLayout: Port + sealed::Sealed + Copy + PartialEq + core::fmt::Debug {
    /// [`HighSpeedPortProgress`] or [`SuperSpeedPortProgress`]. A plan re-exports it as its own
    /// `Progress`, so a plan and its status cannot name different endings.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    type Progress;
    /// The change bits this layout defines: `PORT_CHANGE_DEFINED` (0x001f) or
    /// `SUPER_SPEED_PORT_CHANGE_DEFINED` (0x00f9).
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    const CHANGE_MASK: u16;

    /// Parse the four bytes of a `GET_STATUS` reply for a port of this layout.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    fn parse(reply: &[u8]) -> Result<Self, StatusReplyError>;

    /// Whether the port is powered: bit 8 in USB 2.0 and bit 9 in USB 3.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    fn is_powered(self) -> bool;

    /// The device's speed as this layout reports it.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    fn speed(self) -> Option<Speed>;

    /// The change bits the hub set, `wPortChange` as this layout reads it.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    fn change_bits(self) -> u16;

    /// Whether the hub reported the end of a warm reset. Only a USB 3 port has one.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    fn has_warm_reset_change(self) -> bool {
        false
    }

    /// Whether the port's link state needs a warm reset before a hot reset. Only a USB 3 port has
    /// a link to retrain.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    fn requires_warm_reset(self) -> bool {
        false
    }

    /// The request that clears the lowest change bit set in `pending`, which this layout read.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    fn clear_request(port: NonZeroU8, pending: u16) -> SetupPacket;
}

/// The seal on [`PortStatusLayout`]: a trait other crates cannot implement, so the plan's
/// provided steps are total over the two layouts this crate defines.
pub(crate) mod sealed {
    /// Implemented by any type that may be a [`super::PortStatusLayout`].
    pub trait Sealed {}
}

/// `wPortStatus` bit 0, Current Connect Status (USB 2.0 Table 11-21).
pub(crate) const PORT_CONNECTION: u16 = 0x0001;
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
/// `wPortChange` bit 0, `C_PORT_CONNECTION` in USB 2.0 Table 11-22 and USB 3.2 Table 10-14: the
/// one bit both change words define for a connection change. The plan reads it here because the
/// body that decides a step is generic over the layout and cannot name a family's change enum.
pub(crate) const CONNECTION_CHANGE: u16 = 1 << 0;
/// `wPortChange` bit 4, `C_PORT_RESET` in USB 2.0 Table 11-22 and USB 3.2 Table 10-14: the one
/// bit both change words define for the end of a reset.
pub(crate) const RESET_CHANGE: u16 = 1 << 4;

/// **A change bit of a port** (USB 2.0 Table 11-22): each stays set until the host clears it with
/// [`clear_port_change`]. A later release may add a change, such as `C_PORT_L1` from the Link
/// Power Management addendum to USB 2.0, so a `match` on it ends in a wildcard arm.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum PortChange {
    /// `C_PORT_CONNECTION`, bit 0: a device was plugged in or unplugged.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Connection,
    /// `C_PORT_ENABLE`, bit 1: the hub disabled the port because of an error on it (USB 2.0
    /// section 11.24.2.7.2.2). Enabling a port, or disabling it with [`clear_port_enable`], does
    /// not report this.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Enable,
    /// `C_PORT_SUSPEND`, bit 2: the device finished resuming.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Suspend,
    /// `C_PORT_OVER_CURRENT`, bit 3: the port's over-current state changed.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    OverCurrent,
    /// `C_PORT_RESET`, bit 4: the port finished its reset.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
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

/// **A USB 2.0 port's status and changes**, the reply to [`get_port_status`] (USB 2.0 section
/// 11.24.2.7, Tables 11-21 and 11-22). Only [`HighSpeedPort::parse`] builds one, so no reserved
/// bit is set.
///
/// The type is named for its hub's generation, as USB 2.0 section 11.23.1 names a high-speed hub,
/// and not for the device on the port: a high-speed hub reports a low-speed, full-speed or
/// high-speed device through [`HighSpeedPort::speed`].
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HighSpeedPort {
    /// `wPortStatus`.
    status: u16,
    /// `wPortChange`.
    change: u16,
}

impl HighSpeedPort {
    /// Parse the four bytes of a `GET_STATUS` reply for a port. A longer buffer is accepted and
    /// its tail ignored.
    ///
    /// `wPortStatus` is USB 2.0 Table 11-21 and `wPortChange` Table 11-22: bit 0 is
    /// `PORT_CONNECTION`, 1 `PORT_ENABLE`, 2 `PORT_SUSPEND`, 3 `PORT_OVER_CURRENT`, 4 `PORT_RESET`,
    /// 8 `PORT_POWER`, 9 `PORT_LOW_SPEED`, 10 `PORT_HIGH_SPEED`, 11 `PORT_TEST` and 12
    /// `PORT_INDICATOR`, and bits 5 to 7 and 13 to 15 are reserved. Bits 0, 1, 3 and 4 are
    /// defined in the USB 3 layout too, so a word legal in both cannot be attributed by its
    /// bytes: the type the caller named is the guarantee.
    ///
    /// # Errors
    ///
    /// [`StatusReplyError::Truncated`] when `bytes` holds fewer than [`STATUS_REPLY_BYTES`] bytes,
    /// and [`StatusReplyError::ReservedBits`] when `wPortStatus` sets bit 5, 6, 7, 13, 14 or 15, or
    /// `wPortChange` sets a bit above 4.
    ///
    /// # Examples
    ///
    /// QEMU's `usb-hub` just after a keyboard was plugged into a powered port:
    ///
    /// ```
    /// use universal_serial_bus_host::hub::{HighSpeedPort, PortChange, StatusReplyError};
    ///
    /// # fn main() -> Result<(), StatusReplyError> {
    /// let port = HighSpeedPort::parse(&[0x01, 0x01, 0x01, 0x00])?;
    /// assert!(port.is_connected() && port.is_powered() && !port.is_enabled());
    /// assert!(port.has_changed(PortChange::Connection));
    /// # Ok(())
    /// # }
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn parse(bytes: &[u8]) -> Result<HighSpeedPort, StatusReplyError> {
        let (status, change) = status_words(bytes, PORT_STATUS_DEFINED, PORT_CHANGE_DEFINED)?;
        Ok(HighSpeedPort { status, change })
    }

    /// Whether a device is plugged into the port (Current Connect Status, bit 0).
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::hub::HighSpeedPort;
    ///
    /// assert!(HighSpeedPort::parse(&[0x01, 0x01, 0, 0]).unwrap().is_connected());
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub const fn is_connected(&self) -> bool {
        self.status & PORT_CONNECTION != 0
    }

    /// Whether the port is enabled and carries traffic (bit 1). Only a reset enables a port.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::hub::HighSpeedPort;
    ///
    /// assert!(HighSpeedPort::parse(&[0x03, 0x01, 0, 0]).unwrap().is_enabled());
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub const fn is_enabled(&self) -> bool {
        self.status & PORT_ENABLE != 0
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
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub const fn is_suspended(&self) -> bool {
        self.status & PORT_SUSPEND != 0
    }

    /// Whether the port is over its current limit (bit 3). A hub that reports over-current only
    /// globally leaves it clear.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::hub::HighSpeedPort;
    ///
    /// assert!(HighSpeedPort::parse(&[0x08, 0x00, 0, 0]).unwrap().is_over_current());
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub const fn is_over_current(&self) -> bool {
        self.status & PORT_OVER_CURRENT != 0
    }

    /// Whether the port is being reset (bit 4). The bit clears, and [`PortChange::Reset`] is set,
    /// when the reset finishes.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::hub::HighSpeedPort;
    ///
    /// assert!(HighSpeedPort::parse(&[0x11, 0x01, 0, 0]).unwrap().is_resetting());
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub const fn is_resetting(&self) -> bool {
        self.status & PORT_RESET != 0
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
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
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
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub const fn speed(&self) -> Option<Speed> {
        if !self.is_connected() {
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
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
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
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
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
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub const fn has_changed(&self, change: PortChange) -> bool {
        self.change & change.bit() != 0
    }

    /// Every change set in `wPortChange`, in bit order. A host clears each with
    /// [`clear_port_change`] once it has acted on it.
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
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn changes(&self) -> impl Iterator<Item = PortChange> + use<> {
        let port = *self;
        PortChange::DEFINED
            .into_iter()
            .filter(move |change| port.has_changed(*change))
    }

    /// The whole status word, `wPortStatus`, as the hub sent it. No reserved bit is set.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::hub::HighSpeedPort;
    ///
    /// assert_eq!(HighSpeedPort::parse(&[0x03, 0x01, 0x10, 0x00]).unwrap().status_word(), 0x0103);
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "wPortStatus")]
    pub const fn status_word(&self) -> u16 {
        self.status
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
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "wPortChange")]
    pub const fn change_word(&self) -> u16 {
        self.change
    }
}

/// Each answer is the inherent `const fn` of the same name, so the bit has one expression and a
/// caller holding a concrete status writes what it wrote before the trait existed. The qualified
/// path reaches the inherent method, which name resolution prefers, so no arm recurses.
impl Port for HighSpeedPort {
    fn status_word(&self) -> u16 {
        HighSpeedPort::status_word(self)
    }

    fn is_connected(&self) -> bool {
        HighSpeedPort::is_connected(self)
    }

    fn is_enabled(&self) -> bool {
        HighSpeedPort::is_enabled(self)
    }

    fn is_over_current(&self) -> bool {
        HighSpeedPort::is_over_current(self)
    }

    fn is_resetting(&self) -> bool {
        HighSpeedPort::is_resetting(self)
    }
}

impl sealed::Sealed for HighSpeedPort {}

/// Each answer is the inherent `const fn` or the inherent method of the same name, so a bit has
/// one expression and the layout hook adds no second reading of it. The two warm-reset hooks take
/// the trait's defaults, because a USB 2.0 port has no warm reset and no link state.
impl PortStatusLayout for HighSpeedPort {
    type Progress = HighSpeedPortProgress;
    const CHANGE_MASK: u16 = PORT_CHANGE_DEFINED;

    fn parse(reply: &[u8]) -> Result<HighSpeedPort, StatusReplyError> {
        HighSpeedPort::parse(reply)
    }

    fn is_powered(self) -> bool {
        HighSpeedPort::is_powered(&self)
    }

    fn speed(self) -> Option<Speed> {
        HighSpeedPort::speed(&self)
    }

    fn change_bits(self) -> u16 {
        HighSpeedPort::change_word(&self)
    }

    fn clear_request(port: NonZeroU8, pending: u16) -> SetupPacket {
        clear_port_change(port, lowest_change(pending))
    }
}
