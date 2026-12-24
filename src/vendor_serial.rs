//! **Serial adapters on a vendor's own protocol**: Future Technology Devices International (FTDI),
//! Silicon Labs `CP210x` and `WinChipHead` `CH34x` chips.
//!
//! The abstract control model of [`communications_device`](crate::communications_device) is the
//! standard serial port, and a microcontroller's console usually speaks it. Most serial adapters
//! do not: an FTDI, `CP210x` or `CH34x` part is a vendor-specific interface of class `0xff` with bulk
//! `IN` and bulk `OUT` endpoints, and the host sets the line through the vendor's own control
//! requests. The three families differ in their requests, their register arithmetic and the way
//! they report the modem lines, so each is a module of its own:
//!
//! - [`ftdi`](crate::vendor_serial::ftdi) drives an FTDI part: the 48 megahertz (MHz) FT232B, FT2232D, FT232R and FT-X series, and the
//!   120 MHz FT232H, FT2232H and FT4232H. The chip prefixes every bulk `IN` transfer with two
//!   status bytes, and [`ftdi::Status::parse`](crate::vendor_serial::ftdi::Status::parse) reads them.
//! - [`cp210x`](crate::vendor_serial::cp210x) drives a Silicon Labs `CP210x` part. It sets the line with `SET_LINE_CTL`, reads the
//!   modem status with `GET_MDMSTS`, and takes either a divisor or the rate itself for the baud
//!   generator, by part.
//! - [`ch34x`](crate::vendor_serial::ch34x) drives a `WinChipHead` CH340 or CH341 part. It writes two registers at a time, and
//!   [`ch34x::BaudDivisor`](crate::vendor_serial::ch34x::BaudDivisor) carries the prescaler and divisor the baud generator needs.
//!
//! [`Family::of`](crate::vendor_serial::Family::of) names the family a vendor and product id belong to, so a caller that reads a
//! device descriptor can dispatch to the right module. Each module's `find` function then walks the
//! configuration and answers the interface, its endpoints and, for FTDI, the chip's baud generator.
//!
//! The crate builds the vendor's requests and reads its status bytes. It performs no transfer, and
//! the line's bytes on the bulk endpoints are the caller's.

use crate::descriptor::{DescriptorError, EndpointDescriptor, InterfaceDescriptor, TransferType};
use crate::request::Direction;

/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub mod ch34x;
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub mod cp210x;
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub mod ftdi;

pub use crate::communications_device::{ControlLines, Parity, StopBits};

/// **The vendor family of a serial adapter**, from the device's vendor and product id.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Family {
    /// An FTDI part, whose vendor id is `0x0403`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Ftdi,
    /// A Silicon Labs `CP210x` part, whose vendor id is `0x10c4`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Cp210x,
    /// A `WinChipHead` CH340 or CH341 part, whose vendor id is `0x1a86`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Ch34x,
}

impl Family {
    /// The family `vendor_id` and `product_id` name, or `None` for any other pair.
    ///
    /// The three families share a vendor id with parts that are not serial adapters (an FTDI
    /// parallel first in, first out (FIFO) input, a Silicon Labs microcontroller). Only the product
    /// ids each family's `is_serial_adapter` lists are accepted, here and by every `find`, which
    /// refuses any other. They are the serial parts each vendor publishes, a subset of what
    /// OpenBSD's `uftdi`, `uslcom` and `uchcom` match.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::vendor_serial::Family;
    ///
    /// assert_eq!(Family::of(0x0403, 0x6001), Some(Family::Ftdi));
    /// assert_eq!(Family::of(0x10c4, 0xea60), Some(Family::Cp210x));
    /// assert_eq!(Family::of(0x1a86, 0x7523), Some(Family::Ch34x));
    /// assert_eq!(Family::of(0x0403, 0x6010), Some(Family::Ftdi));
    /// assert_eq!(Family::of(0x1d6b, 0x0002), None);
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn of(vendor_id: u16, product_id: u16) -> Option<Family> {
        if ftdi::is_serial_adapter(vendor_id, product_id) {
            Some(Family::Ftdi)
        } else if cp210x::is_serial_adapter(vendor_id, product_id) {
            Some(Family::Cp210x)
        } else if ch34x::is_serial_adapter(vendor_id, product_id) {
            Some(Family::Ch34x)
        } else {
            None
        }
    }
}

/// **The line settings a serial adapter takes**: the data bits, the parity and the stop bits.
/// [`LineCoding`](crate::communications_device::LineCoding) holds the same three for the abstract
/// control model and adds the rate.
///
/// Only [`LineSettings::new`] builds one, so every value holds a data bit count the three vendor
/// families define: 5, 6, 7 or 8. A `CH34x` part takes no 1.5 stop bits, and [`ch34x::Serial`]
/// refuses them where it builds the request.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineSettings {
    /// The data bits in a character, 5 to 8.
    data_bits: u8,
    /// The parity bit.
    parity: Parity,
    /// The stop bits.
    stop_bits: StopBits,
}

/// **Why a line setting is not one the vendor families define.** Each names the value.
///
/// A later release may add a refusal, so a `match` on it ends in a wildcard arm.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum LineSettingsError {
    /// A data bit count other than 5, 6, 7 or 8.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    UndefinedDataBits {
        /// The count.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        data_bits: u8,
    },
}

/// One line in lower case with no closing period, naming the value that broke the rule.
impl core::fmt::Display for LineSettingsError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::UndefinedDataBits { data_bits } => {
                write!(f, "undefined data bits {data_bits}")
            }
        }
    }
}

impl core::error::Error for LineSettingsError {}

impl LineSettings {
    /// Build line settings.
    ///
    /// # Errors
    ///
    /// [`LineSettingsError::UndefinedDataBits`] unless `data_bits` is 5, 6, 7 or 8.
    ///
    /// # Examples
    ///
    /// The common eight data bits, no parity and one stop bit:
    /// ```
    /// use universal_serial_bus_host::vendor_serial::{LineSettings, Parity, StopBits};
    ///
    /// let settings = LineSettings::new(8, Parity::None, StopBits::One).unwrap();
    /// assert_eq!((settings.data_bits(), settings.parity()), (8, Parity::None));
    /// assert!(LineSettings::new(9, Parity::None, StopBits::One).is_err());
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn new(
        data_bits: u8,
        parity: Parity,
        stop_bits: StopBits,
    ) -> Result<LineSettings, LineSettingsError> {
        match data_bits {
            5..=8 => Ok(LineSettings {
                data_bits,
                parity,
                stop_bits,
            }),
            _ => Err(LineSettingsError::UndefinedDataBits { data_bits }),
        }
    }

    /// The data bits in a character, 5 to 8.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn data_bits(&self) -> u8 {
        self.data_bits
    }

    /// The parity bit.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn parity(&self) -> Parity {
        self.parity
    }

    /// The stop bits.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn stop_bits(&self) -> StopBits {
        self.stop_bits
    }
}

/// Whether `interface` is a vendor-specific interface at alternate setting 0, the only kind the
/// three families offer.
pub(crate) fn is_vendor_interface(interface: &InterfaceDescriptor) -> bool {
    interface.alternate_setting() == 0 && interface.class() == 0xff
}

/// Whether `endpoint` is a bulk endpoint in `direction`, numbered above 0, with packets of at least
/// one byte.
pub(crate) fn is_usable_bulk(endpoint: &EndpointDescriptor, direction: Direction) -> bool {
    endpoint.transfer_type() == TransferType::Bulk
        && endpoint.direction() == direction
        && endpoint.number() != 0
        && endpoint.maximum_packet_size_bytes() != 0
}

/// The interface a family's `find` answers, shared by the three modules so each reports the same
/// facts and the same refusals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SerialInterface {
    configuration: u8,
    interface: u8,
    bulk_in_endpoint: u8,
    bulk_in_maximum_packet_size_bytes: u16,
    bulk_out_endpoint: u8,
    bulk_out_maximum_packet_size_bytes: u16,
}

impl SerialInterface {
    pub(crate) const fn configuration(&self) -> u8 {
        self.configuration
    }

    pub(crate) const fn interface(&self) -> u8 {
        self.interface
    }

    pub(crate) const fn bulk_in_endpoint(&self) -> u8 {
        self.bulk_in_endpoint
    }

    pub(crate) const fn bulk_in_maximum_packet_size_bytes(&self) -> u16 {
        self.bulk_in_maximum_packet_size_bytes
    }

    pub(crate) const fn bulk_out_endpoint(&self) -> u8 {
        self.bulk_out_endpoint
    }

    pub(crate) const fn bulk_out_maximum_packet_size_bytes(&self) -> u16 {
        self.bulk_out_maximum_packet_size_bytes
    }
}

/// **Find the first vendor-specific interface of a configuration with a bulk `IN` and a bulk `OUT`
/// endpoint**, as every FTDI, `CP210x` and `CH34x` serial interface is laid out: alternate setting 0,
/// class `0xff`, each endpoint numbered above 0 with packets of at least one byte. A later
/// interface is taken when an earlier one lacks an endpoint, as a multi-channel part's second
/// channel does.
pub(crate) fn find_serial_interface(
    configuration: &[u8],
) -> Result<Option<SerialInterface>, DescriptorError> {
    use crate::descriptor::{ConfigurationWalk, WalkedDescriptor};

    let walk = ConfigurationWalk::new(configuration)?;
    let configuration_value = walk.header().configuration_value();
    let mut interface: Option<u8> = None;
    let mut bulk_in: Option<EndpointDescriptor> = None;
    let mut bulk_out: Option<EndpointDescriptor> = None;
    for descriptor in walk {
        match descriptor? {
            WalkedDescriptor::Interface(current) => {
                interface = is_vendor_interface(&current).then(|| current.number());
                bulk_in = None;
                bulk_out = None;
            }
            WalkedDescriptor::Endpoint {
                endpoint_descriptor: endpoint,
                ..
            } => {
                if is_usable_bulk(&endpoint, Direction::DeviceToHost) {
                    bulk_in.get_or_insert(endpoint);
                }
                if is_usable_bulk(&endpoint, Direction::HostToDevice) {
                    bulk_out.get_or_insert(endpoint);
                }
                if let (Some(number), Some(input), Some(output)) = (interface, bulk_in, bulk_out) {
                    return Ok(Some(serial_interface(
                        configuration_value,
                        number,
                        input,
                        output,
                    )));
                }
            }
            WalkedDescriptor::Other(_)
            | WalkedDescriptor::InterfaceAssociation(_)
            | WalkedDescriptor::EndpointCompanion { .. } => {}
        }
    }
    Ok(None)
}

/// The answered interface of a complete bulk pair.
fn serial_interface(
    configuration: u8,
    interface: u8,
    bulk_in: EndpointDescriptor,
    bulk_out: EndpointDescriptor,
) -> SerialInterface {
    SerialInterface {
        configuration,
        interface,
        bulk_in_endpoint: bulk_in.number_and_direction(),
        bulk_in_maximum_packet_size_bytes: bulk_in.maximum_packet_size_bytes(),
        bulk_out_endpoint: bulk_out.number_and_direction(),
        bulk_out_maximum_packet_size_bytes: bulk_out.maximum_packet_size_bytes(),
    }
}
