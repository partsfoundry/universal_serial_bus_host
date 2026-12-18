//! **What an Ethernet function's own state carries**: the station address it owns, the packet
//! filter it accepts frames by, and the link, for the Ethernet control model (ECM 1.2) and NCM 1.0.
//!
//! A function's address is in no descriptor. The Ethernet networking functional descriptor carries
//! `iMACAddress`, a string index (ECM 1.2 section 5.4), and the device answers the string when the
//! host asks for it with [`crate::request::get_string_descriptor`]. This module turns that string,
//! once the caller has fetched and parsed it as a [`StringDescriptor`], into the six bytes the
//! caller's own state carries, and answers [`EthernetDevice::station_mac_address`] for a device the
//! match already found.
//!
//! Sixteen hexadecimal digits are not twelve, and the reader refuses a string of any other length
//! before it reads a digit, so a caller that sent the wrong index sees a length and not a byte.
//!
//! [`EthernetLink`] folds the two notifications of ECM 1.2 section 6.3 into the connected flag and
//! the two rates a caller keeps: `NETWORK_CONNECTION` sets the connection and clears the rates on
//! a disconnect, `CONNECTION_SPEED_CHANGE` sets both rates and never changes the connection, and a
//! notification kind this release does not read leaves the link as it was.
//!
//! The names in this module are provisional: the names round on `#95` ratifies each one before a
//! release publishes it.
//!
//! Nothing here sends a request and nothing here reads an endpoint. The address string is the
//! caller's to fetch: this crate computes the bytes and touches no device.

use super::{
    EthernetDevice, Notification, PACKET_TYPE_ALL_MULTICAST, PACKET_TYPE_BROADCAST,
    PACKET_TYPE_DIRECTED, PACKET_TYPE_MULTICAST, PACKET_TYPE_PROMISCUOUS,
};
use crate::descriptor::StringDescriptor;

/// How many UTF-16 code units the address string holds: twelve hexadecimal digits, which is 24
/// bytes of text and a 26-byte string descriptor (ECM 1.2 section 5.4).
const CODE_UNITS: usize = 12;

/// How many bytes those twelve digits name.
const OCTETS: usize = 6;

/// **The station address of an Ethernet function**: the six bytes of `iMACAddress`'s string, in
/// transmission order.
///
/// The only way to make one is [`StationMacAddress::parse`], so every address a caller programs was
/// twelve hexadecimal digits in the string the device answered.
///
/// Provisional: the names round on `#95` ratifies this name before a release publishes it.
///
/// # Examples
///
/// ```
/// use universal_serial_bus_host::descriptor::StringDescriptor;
/// use universal_serial_bus_host::ethernet_device::StationMacAddress;
///
/// # fn main() -> Result<(), Box<dyn core::error::Error>> {
/// let mut bytes = [0u8; 26];
/// bytes[0] = 26;
/// bytes[1] = 3;
/// for (index, digit) in b"001A2B3C4D5E".iter().enumerate() {
///     bytes[2 + index * 2] = *digit;
/// }
/// let descriptor = StringDescriptor::parse(&bytes)?;
/// let address = StationMacAddress::parse(&descriptor)?;
/// assert_eq!(address.to_bytes(), [0x00, 0x1a, 0x2b, 0x3c, 0x4d, 0x5e]);
/// # Ok(())
/// # }
/// ```
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StationMacAddress([u8; OCTETS]);

impl StationMacAddress {
    /// **The address the string names**, in transmission order, high digit of each byte first.
    ///
    /// The count is read before any digit, so a string of another length answers
    /// [`StationMacAddressError::WrongLength`] whatever its length holds. Both fields count UTF-16
    /// code units and not decoded `char`s, since the descriptor holds code units: the count is the
    /// one a caller can check against `bLength`.
    ///
    /// Provisional: the names round on `#95` ratifies this name before a release publishes it.
    ///
    /// # Errors
    ///
    /// A [`StationMacAddressError`], naming how many code units there were, which one is not a
    /// hexadecimal digit, or that the device names no string at all.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn parse(
        descriptor: &StringDescriptor<'_>,
    ) -> Result<StationMacAddress, StationMacAddressError> {
        let count = descriptor.code_units().count();
        if count != CODE_UNITS {
            return Err(StationMacAddressError::WrongLength { code_units: count });
        }
        let mut octets = [0u8; OCTETS];
        for (index, code_unit) in descriptor.code_units().enumerate() {
            let nibble =
                hexadecimal_digit(code_unit).ok_or(StationMacAddressError::NotHexadecimal {
                    code_unit_index: index,
                })?;
            if index % 2 == 0 {
                octets[index / 2] = nibble << 4;
            } else {
                octets[index / 2] |= nibble;
            }
        }
        Ok(StationMacAddress(octets))
    }

    /// The six bytes, in transmission order.
    ///
    /// Provisional: the names round on `#95` ratifies this name before a release publishes it.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn to_bytes(&self) -> [u8; OCTETS] {
        self.0
    }

    /// Whether the address is a group address: bit 0 of the first byte, which the Institute of
    /// Electrical and Electronics Engineers (IEEE) 802 standard leaves clear for an individual
    /// address and sets for a group one.
    ///
    /// Provisional: the names round on `#95` ratifies this name before a release publishes it.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn is_group_mac_address(&self) -> bool {
        self.0[0] & 0x01 != 0
    }

    /// Whether the address is the broadcast address, six bytes of `0xff`.
    ///
    /// Provisional: the names round on `#95` ratifies this name before a release publishes it.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::descriptor::StringDescriptor;
    /// use universal_serial_bus_host::ethernet_device::StationMacAddress;
    ///
    /// # fn main() -> Result<(), Box<dyn core::error::Error>> {
    /// let mut bytes = [0u8; 26];
    /// bytes[0] = 26;
    /// bytes[1] = 3;
    /// for (index, digit) in b"030000000001".iter().enumerate() {
    ///     bytes[2 + index * 2] = *digit;
    /// }
    /// let descriptor = StringDescriptor::parse(&bytes)?;
    /// let station_mac = StationMacAddress::parse(&descriptor)?;
    /// assert!(station_mac.is_group_mac_address() && !station_mac.is_broadcast());
    /// # Ok(())
    /// # }
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn is_broadcast(&self) -> bool {
        self.0[0] == 0xff
            && self.0[1] == 0xff
            && self.0[2] == 0xff
            && self.0[3] == 0xff
            && self.0[4] == 0xff
            && self.0[5] == 0xff
    }
}

impl EthernetDevice {
    /// **The station address of this device**, from the string at its `iMACAddress` index that the
    /// caller fetched and parsed.
    ///
    /// A device whose index is 0 is refused before the descriptor is read: ECM 1.2 section 5.4 says
    /// the field is never zero, and a zero index names no string.
    ///
    /// Provisional: the names round on `#95` ratifies this name before a release publishes it.
    ///
    /// # Examples
    /// ```
    /// use universal_serial_bus_host::descriptor::StringDescriptor;
    /// use universal_serial_bus_host::ethernet_device::{find_ethernet_device, StationMacAddress};
    ///
    /// # fn main() -> Result<(), Box<dyn core::error::Error>> {
    /// let configuration = [
    ///     0x09, 0x02, 0x47, 0x00, 0x02, 0x01, 0x00, 0xc0, 0x32, 0x09, 0x04, 0x00, 0x00, 0x01,
    ///     0x02, 0x06, 0x00, 0x05, 0x05, 0x24, 0x00, 0x10, 0x01, 0x05, 0x24, 0x06, 0x00,
    ///     0x01, 0x0d, 0x24, 0x0f, 0x07, 0x00, 0x00, 0x00, 0x00, 0xea, 0x05, 0x00, 0x00,
    ///     0x00, 0x07, 0x05, 0x81, 0x03, 0x10, 0x00, 0x20, 0x09, 0x04, 0x01, 0x00, 0x02,
    ///     0x0a, 0x00, 0x00, 0x00, 0x07, 0x05, 0x82, 0x02, 0x40, 0x00, 0x00, 0x07, 0x05,
    ///     0x02, 0x02, 0x40, 0x00, 0x00,
    /// ];
    /// let device = find_ethernet_device(&configuration)?;
    /// let mut bytes = [0u8; 26];
    /// bytes[0] = 26;
    /// bytes[1] = 3;
    /// for (index, digit) in b"001A2B3C4D5E".iter().enumerate() {
    ///     bytes[2 + index * 2] = *digit;
    /// }
    /// let descriptor = StringDescriptor::parse(&bytes)?;
    /// assert_eq!(device.station_mac_address(&descriptor)?.to_bytes()[5], 0x5e);
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// [`StationMacAddressError::NoMacAddressString`] for the zero index, and otherwise what
    /// [`StationMacAddress::parse`] answers.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn station_mac_address(
        &self,
        descriptor: &StringDescriptor<'_>,
    ) -> Result<StationMacAddress, StationMacAddressError> {
        if self.mac_address_string_index() == 0 {
            return Err(StationMacAddressError::NoMacAddressString);
        }
        StationMacAddress::parse(descriptor)
    }
}

/// The value of a hexadecimal digit, or `None` for any other code unit.
fn hexadecimal_digit(code_unit: u16) -> Option<u8> {
    match code_unit {
        0x30..=0x39 => Some((code_unit - 0x30) as u8),
        0x41..=0x46 => Some((code_unit - 0x41) as u8 + 10),
        0x61..=0x66 => Some((code_unit - 0x61) as u8 + 10),
        _ => None,
    }
}

/// The twelve digits, in lower case, in the form the descriptor gives them.
impl core::fmt::Display for StationMacAddress {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        for octet in self.0 {
            write!(f, "{octet:02x}")?;
        }
        Ok(())
    }
}

impl core::error::Error for StationMacAddress {}

/// **Why a string is not a station address.** Each names what broke the rule.
///
/// A later release may add a refusal, so a `match` on it ends in a wildcard arm.
///
/// Provisional: the names round on `#95` ratifies these names before a release publishes them.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum StationMacAddressError {
    /// Not the twelve code units an address string holds.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    WrongLength {
        /// How many UTF-16 code units there were, not decoded `char`s: a surrogate pair is two.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        code_units: usize,
    },
    /// A code unit that is not a hexadecimal digit: not `0` to `9`, `A` to `F` or `a` to `f`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    NotHexadecimal {
        /// The index of the first such code unit, counting from 0. A surrogate pair reports the
        /// index of its high half, and an unpaired surrogate its own.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        code_unit_index: usize,
    },
    /// The device names no address string: `iMACAddress` is 0, which names none.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    NoMacAddressString,
}

/// One line in lower case with no closing period, naming what broke the rule.
impl core::fmt::Display for StationMacAddressError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::WrongLength { code_units } => {
                write!(
                    f,
                    "a station address string of {code_units} code units, not 12"
                )
            }
            Self::NotHexadecimal { code_unit_index } => {
                write!(f, "code unit {code_unit_index} is not a hexadecimal digit")
            }
            Self::NoMacAddressString => f.write_str("the device names no address string"),
        }
    }
}

impl core::error::Error for StationMacAddressError {}

/// **The link an Ethernet function reports**, folded from the two notifications of ECM 1.2 section
/// 6.3: whether the link is connected, and the downlink and uplink rates when a rate is known.
///
/// The link starts disconnected with no rate known ([`EthernetLink::disconnected`]). A
/// `NETWORK_CONNECTION` sets the connection and clears both rates on a disconnect, because a rate
/// of a link that is down describes nothing. A `CONNECTION_SPEED_CHANGE` sets both rates and never
/// changes the connection, because the notification reports a rate and not a state. A rate the
/// notification reports as 0 answers `Some(0)`; `None` is a rate no `CONNECTION_SPEED_CHANGE` has
/// reported since the last disconnect. A notification kind this release does not read leaves the
/// link as it was.
///
/// Provisional: the names round on `#95` ratifies this name before a release publishes it.
///
/// # Examples
///
/// ```
/// use universal_serial_bus_host::ethernet_device::{
///     EthernetLink, NetworkConnection, Notification,
/// };
///
/// # fn main() -> Result<(), Box<dyn core::error::Error>> {
/// let connection = NetworkConnection::parse(&[0xa1, 0x00, 1, 0, 0, 0, 0, 0])?;
/// let mut link = EthernetLink::disconnected();
/// link.apply(Notification::NetworkConnection(connection));
/// assert!(link.is_connected());
/// assert_eq!(link.downlink_bits_per_second(), None);
/// # Ok(())
/// # }
/// ```
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EthernetLink {
    /// Whether the last `NETWORK_CONNECTION` read reported a connected link.
    connected: bool,
    /// The downlink rate of the last `CONNECTION_SPEED_CHANGE` since a disconnect, in bits per
    /// second.
    downlink_bits_per_second: Option<u32>,
    /// The uplink rate of the last `CONNECTION_SPEED_CHANGE` since a disconnect, in bits per
    /// second.
    uplink_bits_per_second: Option<u32>,
}

impl EthernetLink {
    /// **A link before any notification**: disconnected, with neither rate known.
    ///
    /// Provisional: the names round on `#95` ratifies this name before a release publishes it.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::ethernet_device::EthernetLink;
    ///
    /// let link = EthernetLink::disconnected();
    /// assert!(!link.is_connected());
    /// assert_eq!(link.downlink_bits_per_second(), None);
    /// assert_eq!(link.uplink_bits_per_second(), None);
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn disconnected() -> EthernetLink {
        EthernetLink {
            connected: false,
            downlink_bits_per_second: None,
            uplink_bits_per_second: None,
        }
    }

    /// **Whether the link is connected**: what the last `NETWORK_CONNECTION` reported, and false
    /// before any.
    ///
    /// Provisional: the names round on `#95` ratifies this name before a release publishes it.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::ethernet_device::{
    ///     EthernetLink, NetworkConnection, Notification,
    /// };
    ///
    /// # fn main() -> Result<(), Box<dyn core::error::Error>> {
    /// let mut link = EthernetLink::disconnected();
    /// let connection = NetworkConnection::parse(&[0xa1, 0x00, 1, 0, 0, 0, 0, 0])?;
    /// link.apply(Notification::NetworkConnection(connection));
    /// assert!(link.is_connected());
    /// # Ok(())
    /// # }
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn is_connected(&self) -> bool {
        self.connected
    }

    /// **The downlink rate**, in bits per second, of the last `CONNECTION_SPEED_CHANGE` read since
    /// the last disconnect, or `None` when none has reported one.
    ///
    /// Provisional: the names round on `#95` ratifies this name before a release publishes it.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::ethernet_device::{
    ///     ConnectionSpeedChange, EthernetLink, Notification,
    /// };
    ///
    /// # fn main() -> Result<(), Box<dyn core::error::Error>> {
    /// let change = ConnectionSpeedChange::parse(&[
    ///     0xa1, 0x2a, 0, 0, 0, 0, 8, 0, //
    ///     0x00, 0xe1, 0xf5, 0x05, 0x00, 0xe1, 0xf5, 0x05,
    /// ])?;
    /// let mut link = EthernetLink::disconnected();
    /// link.apply(Notification::ConnectionSpeedChange(change));
    /// assert_eq!(link.downlink_bits_per_second(), Some(100_000_000));
    /// # Ok(())
    /// # }
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn downlink_bits_per_second(&self) -> Option<u32> {
        self.downlink_bits_per_second
    }

    /// **The uplink rate**, in bits per second, of the last `CONNECTION_SPEED_CHANGE` read since
    /// the last disconnect, or `None` when none has reported one.
    ///
    /// Provisional: the names round on `#95` ratifies this name before a release publishes it.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::ethernet_device::{
    ///     ConnectionSpeedChange, EthernetLink, Notification,
    /// };
    ///
    /// # fn main() -> Result<(), Box<dyn core::error::Error>> {
    /// let change = ConnectionSpeedChange::parse(&[
    ///     0xa1, 0x2a, 0, 0, 0, 0, 8, 0, //
    ///     0x00, 0xe1, 0xf5, 0x05, 0x00, 0xe1, 0xf5, 0x05,
    /// ])?;
    /// let mut link = EthernetLink::disconnected();
    /// link.apply(Notification::ConnectionSpeedChange(change));
    /// assert_eq!(link.uplink_bits_per_second(), Some(100_000_000));
    /// # Ok(())
    /// # }
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn uplink_bits_per_second(&self) -> Option<u32> {
        self.uplink_bits_per_second
    }

    /// **Fold one notification into the link**, keeping what the last notification this release
    /// reads said.
    ///
    /// A `NETWORK_CONNECTION` sets the connection and clears both rates on a disconnect. A
    /// `CONNECTION_SPEED_CHANGE` sets both rates, including a reported 0 as `Some(0)`, and never
    /// changes the connection. A notification kind this release does not read is ignored.
    ///
    /// Provisional: the names round on `#95` ratifies this name before a release publishes it.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::ethernet_device::{
    ///     ConnectionSpeedChange, EthernetLink, NetworkConnection, Notification,
    /// };
    ///
    /// # fn main() -> Result<(), Box<dyn core::error::Error>> {
    /// let mut link = EthernetLink::disconnected();
    /// let connection = NetworkConnection::parse(&[0xa1, 0x00, 1, 0, 0, 0, 0, 0])?;
    /// link.apply(Notification::NetworkConnection(connection));
    /// let change = ConnectionSpeedChange::parse(&[
    ///     0xa1, 0x2a, 0, 0, 0, 0, 8, 0, //
    ///     0x00, 0xe1, 0xf5, 0x05, 0x00, 0xe1, 0xf5, 0x05,
    /// ])?;
    /// link.apply(Notification::ConnectionSpeedChange(change));
    /// assert!(link.is_connected());
    /// assert_eq!(link.downlink_bits_per_second(), Some(100_000_000));
    ///
    /// let disconnect = NetworkConnection::parse(&[0xa1, 0x00, 0, 0, 0, 0, 0, 0])?;
    /// link.apply(Notification::NetworkConnection(disconnect));
    /// assert_eq!(link.downlink_bits_per_second(), None);
    /// # Ok(())
    /// # }
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn apply(&mut self, notification: Notification) {
        match notification {
            Notification::NetworkConnection(connection) => {
                self.connected = connection.is_connected();
                if !self.connected {
                    self.downlink_bits_per_second = None;
                    self.uplink_bits_per_second = None;
                }
            }
            Notification::ConnectionSpeedChange(change) => {
                self.downlink_bits_per_second = Some(change.downlink_bits_per_second());
                self.uplink_bits_per_second = Some(change.uplink_bits_per_second());
            }
            // `Notification` is `non_exhaustive`, so a later notification lands here and leaves
            // the link as the last one read set it.
            #[expect(
                unreachable_patterns,
                reason = "Notification is defined in this crate, so a local match is exhaustive today; the arm is what a new notification meets first"
            )]
            _ => {}
        }
    }
}

/// **The frames an Ethernet function accepts**: the packet filter word of ECM 1.2 table 12.
///
/// # Examples
///
/// ```
/// use universal_serial_bus_host::ethernet_device::{PacketFilter, PacketType};
/// let filter = PacketFilter::new().with(PacketType::Directed).with(PacketType::Broadcast);
/// assert!(filter.accepts(PacketType::Directed) && !filter.accepts(PacketType::Multicast));
/// assert_eq!(PacketFilter::from_bits(filter.to_bits()), Ok(filter));
/// assert!(!filter.is_empty() && PacketFilter::from_bits(0x0020).is_err());
/// assert_eq!(PacketFilter::default(), PacketFilter::new());
/// ```
///
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PacketFilter(u16);

impl PacketFilter {
    /// **The empty filter**: no frame class accepted.
    ///
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn new() -> PacketFilter {
        PacketFilter(0)
    }
    /// **The filter with `packet_type` added**: sets that frame class's bit.
    ///
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn with(self, packet_type: PacketType) -> PacketFilter {
        PacketFilter(self.0 | packet_type.bit())
    }
    /// **Whether `packet_type` is accepted**: that frame class's bit is set.
    ///
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn accepts(&self, packet_type: PacketType) -> bool {
        self.0 & packet_type.bit() != 0
    }
    /// **The `u16` word** the request's `wValue` carries.
    ///
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn to_bits(&self) -> u16 {
        self.0
    }
    /// **A filter from a word**, refusing any reserved bit.
    ///
    /// # Errors
    ///
    /// [`PacketFilterError::ReservedBits`] carrying the whole word when a reserved bit is set.
    ///
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use = "the result refuses reserved bits and must be handled"]
    pub const fn from_bits(bits: u16) -> Result<PacketFilter, PacketFilterError> {
        if bits
            & !(PACKET_TYPE_PROMISCUOUS
                | PACKET_TYPE_ALL_MULTICAST
                | PACKET_TYPE_DIRECTED
                | PACKET_TYPE_BROADCAST
                | PACKET_TYPE_MULTICAST)
            != 0
        {
            return Err(PacketFilterError::ReservedBits { bits });
        }
        Ok(PacketFilter(bits))
    }
    /// **Whether no frame class is accepted**: the word is 0.
    ///
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.0 == 0
    }
}
/// **One frame class an Ethernet function can accept**: one bit of the packet filter word.
///
/// # Examples
///
/// ```
/// use universal_serial_bus_host::ethernet_device::{PacketFilter, PacketType};
/// assert!(PacketFilter::new().with(PacketType::Promiscuous).accepts(PacketType::Promiscuous));
/// ```
///
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum PacketType {
    /// Every frame.
    ///
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Promiscuous,
    /// Every multicast frame, without the filter's list.
    ///
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    AllMulticast,
    /// The frames addressed to the device's MAC address.
    ///
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Directed,
    /// The broadcast frames.
    ///
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Broadcast,
    /// The multicast frames the device's list names.
    ///
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Multicast,
}
impl PacketType {
    /// The `PACKET_TYPE_*` bit this frame class names.
    const fn bit(self) -> u16 {
        match self {
            Self::Promiscuous => PACKET_TYPE_PROMISCUOUS,
            Self::AllMulticast => PACKET_TYPE_ALL_MULTICAST,
            Self::Directed => PACKET_TYPE_DIRECTED,
            Self::Broadcast => PACKET_TYPE_BROADCAST,
            Self::Multicast => PACKET_TYPE_MULTICAST,
        }
    }
}
/// **Why a word is not a packet filter**: a bit outside the five frame classes is set.
///
/// # Examples
///
/// ```
/// use universal_serial_bus_host::ethernet_device::PacketFilter;
/// let error = PacketFilter::from_bits(0x0020).unwrap_err();
/// assert_eq!(error.to_string(), "packet filter sets reserved bits: 0x0020");
/// ```
///
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum PacketFilterError {
    /// The word sets at least one reserved bit, above bit 4.
    ///
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    ReservedBits {
        /// The whole word passed to `from_bits`, with no masking.
        ///
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        bits: u16,
    },
}
/// One line in lower case with no closing period, naming what broke the rule.
impl core::fmt::Display for PacketFilterError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::ReservedBits { bits } => {
                write!(f, "packet filter sets reserved bits: {bits:#06x}")
            }
        }
    }
}
impl core::error::Error for PacketFilterError {}

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod verification {
    use super::*;
    use crate::descriptor::STRING;
    use crate::ethernet_device::{ConnectionSpeedChange, NetworkConnection};

    /// The digit mapping again, written here so the harness spells the bytes back from its own
    /// reading of the digits and not from the reader's.
    fn nibble(code_unit: u16) -> u8 {
        match code_unit {
            0x30..=0x39 => (code_unit - 0x30) as u8,
            0x41..=0x46 => (code_unit - 0x41) as u8 + 10,
            _ => (code_unit - 0x61) as u8 + 10,
        }
    }

    /// Whether `code_unit` is a hexadecimal digit.
    fn is_digit(code_unit: u16) -> bool {
        matches!(code_unit, 0x30..=0x39 | 0x41..=0x46 | 0x61..=0x66)
    }

    /// Falsification: replayable `falsifications/ethernet_device.networking.verification.the_station_mac_address_reader_is_total_and_accepts_only_twelve_hexadecimal_digits.patch`
    /// **Neither parser panics, and the address reader accepts exactly the strings of twelve
    /// hexadecimal digits, which it answers as the six bytes those digits name**: for every string
    /// descriptor of up to 40 bytes, with its `bLength` and every code-unit byte the solver's, and
    /// every prefix of one. Forty bytes is nineteen code units, so the 26-byte accept path lies
    /// inside the bound. The harness opens with a concrete witness, so its accept path is not a
    /// premise the solver may never satisfy.
    #[kani::proof]
    #[kani::unwind(24)]
    fn the_station_mac_address_reader_is_total_and_accepts_only_twelve_hexadecimal_digits() {
        // The witness: `001122334455`, the 26-byte descriptor a device sends for it.
        let mut witness = [0u8; 26];
        witness[0] = 26;
        witness[1] = STRING;
        for (index, digit) in b"001122334455".iter().enumerate() {
            witness[2 + index * 2] = *digit;
        }
        let descriptor = StringDescriptor::parse(&witness).unwrap();
        let station_mac = StationMacAddress::parse(&descriptor).unwrap();
        assert!(
            station_mac.to_bytes() == [0x00, 0x11, 0x22, 0x33, 0x44, 0x55],
            "the witness is accepted and spelled back"
        );

        // The symbolic half.
        let mut bytes: [u8; 40] = kani::any();
        bytes[1] = STRING;
        let length: usize = kani::any();
        kani::assume(length <= bytes.len());
        let Ok(descriptor) = StringDescriptor::parse(&bytes[..length]) else {
            return;
        };
        let count = descriptor.code_units().count();
        let all_digits = descriptor.code_units().all(is_digit);
        match StationMacAddress::parse(&descriptor) {
            Ok(station_mac) => {
                assert!(count == 12, "only twelve code units are accepted");
                assert!(all_digits, "only hexadecimal digits are accepted");
                let mut named = [0u8; 6];
                for (index, code_unit) in descriptor.code_units().enumerate() {
                    if index % 2 == 0 {
                        named[index / 2] = nibble(code_unit) << 4;
                    } else {
                        named[index / 2] |= nibble(code_unit);
                    }
                }
                assert!(station_mac.to_bytes() == named, "the bytes the digits name");
            }
            Err(StationMacAddressError::WrongLength { code_units }) => {
                assert!(code_units == count, "the count it read");
                assert!(count != 12, "a length that is not twelve");
            }
            Err(StationMacAddressError::NotHexadecimal { code_unit_index }) => {
                assert!(count == 12, "the digits are read only at twelve code units");
                assert!(code_unit_index < 12, "an index inside the string");
                assert!(
                    !is_digit(descriptor.code_units().nth(code_unit_index).unwrap()),
                    "the unit at that index is not a digit"
                );
                assert!(
                    descriptor.code_units().take(code_unit_index).all(is_digit),
                    "every earlier unit is a digit"
                );
            }
            Err(_) => panic!("a refusal this release does not answer"),
        }
    }

    /// Falsification: replayable `falsifications/ethernet_device.networking.verification.the_ethernet_link_folds_the_two_notifications_into_its_state.patch`
    /// **The link folds the two notifications into its state**: a `NETWORK_CONNECTION` sets the
    /// connection and clears both rates on a disconnect, a `CONNECTION_SPEED_CHANGE` sets both
    /// rates and leaves the connection alone, a reported 0 is `Some(0)`, and neither notification
    /// panics. A concrete witness opens the harness, and the symbolic half runs four arbitrary
    /// notifications through both the link and a model written here, checking the link after each.
    #[kani::proof]
    #[kani::unwind(5)]
    fn the_ethernet_link_folds_the_two_notifications_into_its_state() {
        // The witness: connect, report 100 megabits each way, then disconnect.
        let mut link = EthernetLink::disconnected();
        assert!(!link.is_connected());
        assert_eq!(link.downlink_bits_per_second(), None);
        assert_eq!(link.uplink_bits_per_second(), None);
        let connected = NetworkConnection::parse(&[0xa1, 0x00, 1, 0, 0, 0, 0, 0]).unwrap();
        link.apply(Notification::NetworkConnection(connected));
        assert!(link.is_connected());
        let mut change_bytes = [0xa1, 0x2a, 0, 0, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        change_bytes[8..12].copy_from_slice(&100_000_000u32.to_le_bytes());
        change_bytes[12..16].copy_from_slice(&100_000_000u32.to_le_bytes());
        let change = ConnectionSpeedChange::parse(&change_bytes).unwrap();
        link.apply(Notification::ConnectionSpeedChange(change));
        assert_eq!(link.downlink_bits_per_second(), Some(100_000_000));
        assert_eq!(link.uplink_bits_per_second(), Some(100_000_000));
        let disconnected = NetworkConnection::parse(&[0xa1, 0x00, 0, 0, 0, 0, 0, 0]).unwrap();
        link.apply(Notification::NetworkConnection(disconnected));
        assert!(!link.is_connected());
        assert_eq!(link.downlink_bits_per_second(), None);
        assert_eq!(link.uplink_bits_per_second(), None);

        // The symbolic half, against a model of the two notifications.
        let mut link = EthernetLink::disconnected();
        let mut connected = false;
        let mut downlink: Option<u32> = None;
        let mut uplink: Option<u32> = None;
        for _ in 0..4 {
            let notification = if kani::any() {
                Notification::NetworkConnection(NetworkConnection {
                    interface: kani::any(),
                    connected: kani::any(),
                })
            } else {
                Notification::ConnectionSpeedChange(ConnectionSpeedChange {
                    interface: kani::any(),
                    downlink_bits_per_second: kani::any(),
                    uplink_bits_per_second: kani::any(),
                })
            };
            link.apply(notification);
            match notification {
                Notification::NetworkConnection(connection) => {
                    connected = connection.is_connected();
                    if !connected {
                        downlink = None;
                        uplink = None;
                    }
                }
                Notification::ConnectionSpeedChange(change) => {
                    downlink = Some(change.downlink_bits_per_second());
                    uplink = Some(change.uplink_bits_per_second());
                }
                #[expect(
                    unreachable_patterns,
                    reason = "Notification is defined in this crate, so a local match is exhaustive today; the arm is what a new notification meets first"
                )]
                _ => panic!("a notification this release does not answer"),
            }
            let model = EthernetLink {
                connected,
                downlink_bits_per_second: downlink,
                uplink_bits_per_second: uplink,
            };
            assert!(link == model, "the link after each notification");
        }
    }

    /// Falsification: replayable `falsifications/ethernet_device.networking.verification.the_packet_filter_is_total_and_accepts_only_the_five_packet_type_bits.patch`
    /// **The packet filter is total and accepts only the five packet type bits**: for every `u16`,
    /// `PacketFilter::from_bits` never panics, answers `Ok` only without reserved bits and `Err`
    /// with the whole word, checking `to_bits`, `accepts`, `with` and `is_empty`.
    #[kani::proof]
    fn the_packet_filter_is_total_and_accepts_only_the_five_packet_type_bits() {
        // The witness: Directed and Broadcast.
        assert!(PacketFilter::new().is_empty());
        let filter = PacketFilter::new()
            .with(PacketType::Directed)
            .with(PacketType::Broadcast);
        assert!(filter.to_bits() == 0x000c);
        assert!(filter.accepts(PacketType::Directed) && filter.accepts(PacketType::Broadcast));
        assert!(
            !filter.accepts(PacketType::Promiscuous)
                && !filter.accepts(PacketType::AllMulticast)
                && !filter.accepts(PacketType::Multicast)
        );
        // The symbolic half. The mapping uses the five constants, not the private helper.
        let types = [
            (PacketType::Promiscuous, PACKET_TYPE_PROMISCUOUS),
            (PacketType::AllMulticast, PACKET_TYPE_ALL_MULTICAST),
            (PacketType::Directed, PACKET_TYPE_DIRECTED),
            (PacketType::Broadcast, PACKET_TYPE_BROADCAST),
            (PacketType::Multicast, PACKET_TYPE_MULTICAST),
        ];
        let known = PACKET_TYPE_PROMISCUOUS
            | PACKET_TYPE_ALL_MULTICAST
            | PACKET_TYPE_DIRECTED
            | PACKET_TYPE_BROADCAST
            | PACKET_TYPE_MULTICAST;
        let bits: u16 = kani::any();
        match PacketFilter::from_bits(bits) {
            Ok(filter) => {
                assert!(
                    bits & !known == 0,
                    "only the five packet type bits are accepted"
                );
                assert!(
                    filter.to_bits() == bits,
                    "an accepted word answers its own bits"
                );
                for (packet_type, constant) in types {
                    assert!(filter.accepts(packet_type) == (bits & constant != 0));
                    assert!(filter.with(packet_type).to_bits() == (bits | constant));
                }
                assert!(filter.is_empty() == (bits == 0), "empty exactly at zero");
            }
            Err(PacketFilterError::ReservedBits { bits: refused }) => {
                assert!(
                    bits & !known != 0,
                    "only a word with a reserved bit is refused"
                );
                assert!(refused == bits, "the refusal carries the whole word");
            }
        }
    }
}
