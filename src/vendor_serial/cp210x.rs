//! **A serial adapter on a Silicon Labs `CP210x` chip** (Silicon Labs' CP2102/9 datasheet and
//! application note AN205, called AN205 below).
//!
//! A `CP210x` serial part is a vendor-specific interface of class `0xff` at alternate setting 0 with
//! a bulk `IN` and a bulk `OUT` endpoint. Its control requests are addressed to the interface and
//! carry their data in the setup packet or a data stage:
//!
//! - [`Serial::enable_uart`](crate::vendor_serial::cp210x::Serial::enable_uart) (`IFC_ENABLE`, interface enable) turns the part on and off.
//! - [`Serial::set_baud_rate`](crate::vendor_serial::cp210x::Serial::set_baud_rate) (`SET_BAUDRATE`) carries the rate itself in a four-byte data stage, and
//!   [`Serial::set_baud_divisor`](crate::vendor_serial::cp210x::Serial::set_baud_divisor) (`SET_BAUDDIV`) carries the 16-bit divisor
//!   [`divisor`](crate::vendor_serial::cp210x::divisor) computes, 3,686,400 divided by the rate.
//! - [`Serial::set_line_control`](crate::vendor_serial::cp210x::Serial::set_line_control) (`SET_LINE_CTL`) carries the data bits, parity and stop bits.
//! - [`Serial::set_flow_control`](crate::vendor_serial::cp210x::Serial::set_flow_control) (`SET_FLOW`) carries the 16 bytes of [`FlowControl`](crate::vendor_serial::cp210x::FlowControl), the handshake and
//!   the XON and XOFF limits.
//! - [`Serial::get_modem_status`](crate::vendor_serial::cp210x::Serial::get_modem_status) (`GET_MDMSTS`) answers one byte, which [`ModemStatus::parse`](crate::vendor_serial::cp210x::ModemStatus::parse) reads.
//!
//! The 0x1E request takes the rate because the generator's divisor is the part's business. AN205's
//! table maps a requested rate to the rate a CP2101, CP2102 or CP2103 reaches;
//! [`reached_bits_per_second`](crate::vendor_serial::cp210x::reached_bits_per_second) holds that table. The requests are OpenBSD's `uslcom` in shape, and the arithmetic is AN205's.
//!
//! [`find`](crate::vendor_serial::cp210x::find) matches the interface and the part.

use crate::descriptor::DescriptorError;
use crate::request::{Direction, Recipient, RequestKind, RequestType, SetupPacket};
use crate::vendor_serial::{ControlLines, LineSettings, Parity, StopBits, find_serial_interface};

/// Silicon Labs' vendor id.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const VENDOR_ID: u16 = 0x10c4;
/// The product ids Silicon Labs publishes for its `CP210x` bridges and their update modes.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const PRODUCT_IDS: [u16; 7] = [0xea60, 0xea61, 0xea63, 0xea70, 0xea71, 0xea7a, 0xea7b];
/// The rate the 16-bit divisor divides, in hertz: 0x384000.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const BAUD_RATE_GENERATOR_HERTZ: u32 = 3_686_400;

/// The vendor request `CP210X_IFC_ENABLE` (`0x00`), interface enable, which turns the
/// universal asynchronous receiver-transmitter (UART) on or off.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CP210X_IFC_ENABLE", alias = "IFC_ENABLE")]
pub const INTERFACE_ENABLE: u8 = 0x00;
/// The vendor request `CP210X_SET_BAUDDIV` (`0x01`), which carries the 16-bit divisor.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CP210X_SET_BAUDDIV")]
pub const SET_BAUD_DIVISOR: u8 = 0x01;
/// The vendor request `CP210X_GET_BAUDDIV` (`0x02`).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CP210X_GET_BAUDDIV")]
pub const GET_BAUD_DIVISOR: u8 = 0x02;
/// The vendor request `CP210X_SET_LINE_CTL` (`0x03`).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CP210X_SET_LINE_CTL")]
pub const SET_LINE_CONTROL: u8 = 0x03;
/// The vendor request `CP210X_GET_LINE_CTL` (`0x04`).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CP210X_GET_LINE_CTL")]
pub const GET_LINE_CONTROL: u8 = 0x04;
/// The vendor request `CP210X_SET_BREAK` (`0x05`).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CP210X_SET_BREAK")]
pub const SET_BREAK: u8 = 0x05;
/// The vendor request `CP210X_SET_MHS` (`0x07`), which raises or lowers the control lines.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CP210X_SET_MHS")]
pub const SET_MODEM_HANDSHAKE: u8 = 0x07;
/// The vendor request `CP210X_GET_MDMSTS` (`0x08`), which answers the modem status byte.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CP210X_GET_MDMSTS")]
pub const GET_MODEM_STATUS: u8 = 0x08;
/// The vendor request `CP210X_SET_FLOW` (`0x13`), which takes the 16 bytes of [`FlowControl`].
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CP210X_SET_FLOW")]
pub const SET_FLOW_CONTROL: u8 = 0x13;
/// The vendor request `CP210X_GET_FLOW` (`0x14`), which answers the 16 bytes of [`FlowControl`].
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CP210X_GET_FLOW")]
pub const GET_FLOW_CONTROL: u8 = 0x14;
/// The vendor request `CP210X_SET_BAUDRATE` (`0x1e`), whose data stage is the rate.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CP210X_SET_BAUDRATE")]
pub const SET_BAUD_RATE: u8 = 0x1e;

/// The `wValue` of `CP210X_IFC_ENABLE` that turns the part on.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const UART_ENABLE: u16 = 0x0001;
/// The `wValue` of `CP210X_IFC_ENABLE` that turns the part off.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const UART_DISABLE: u16 = 0x0000;

/// The `wValue` mask of the data bits, bits 11:8.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "BITS_DATA_MASK")]
pub const DATA_BITS_MASK: u16 = 0x0f00;
/// The `wValue` mask of the parity, bits 6:4.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "BITS_PARITY_MASK")]
pub const PARITY_MASK: u16 = 0x00f0;
/// The `wValue` mask of the stop bits, bits 3:0.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "BITS_STOP_MASK")]
pub const STOP_BITS_MASK: u16 = 0x000f;

/// The modem status byte's data terminal ready bit.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CONTROL_DTR")]
pub const DATA_TERMINAL_READY_MASK: u8 = 0x01;
/// The modem status byte's request to send bit.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CONTROL_RTS")]
pub const REQUEST_TO_SEND_MASK: u8 = 0x02;
/// The modem status byte's clear to send bit.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CONTROL_CTS")]
pub const CLEAR_TO_SEND_MASK: u8 = 0x10;
/// The modem status byte's data set ready bit.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CONTROL_DSR")]
pub const DATA_SET_READY_MASK: u8 = 0x20;
/// The modem status byte's ring indicator bit.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CONTROL_RING")]
pub const RING_INDICATOR_MASK: u8 = 0x40;
/// The modem status byte's carrier detect bit.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CONTROL_DCD")]
pub const CARRIER_DETECT_MASK: u8 = 0x80;

/// How many bytes `GET_MDMSTS` answers.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const MODEM_STATUS_BYTES: usize = 1;
/// How many bytes `GET_FLOW` and `SET_FLOW` carry.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const FLOW_CONTROL_BYTES: usize = 16;

/// Whether `vendor_id` and `product_id` name a `CP210x` part this module drives.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[must_use]
pub const fn is_serial_adapter(vendor_id: u16, product_id: u16) -> bool {
    vendor_id == VENDOR_ID
        && matches!(
            product_id,
            0xea60 | 0xea61 | 0xea63 | 0xea70 | 0xea71 | 0xea7a | 0xea7b
        )
}

/// **Why a `CP210x` serial adapter was not found, or a request was not built.**
///
/// A later release may add a refusal, or a field to one, so a `match` on it ends in a wildcard
/// arm and a pattern on a variant's fields ends in `..`.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Cp210xError {
    /// The configuration itself was refused, before the interface was found.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Descriptor(DescriptorError),
    /// The vendor and product id are not one of the parts in this module.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    NotCp210x,
    /// The configuration has no vendor-specific interface with a bulk `IN` and a bulk `OUT`
    /// endpoint.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    NoSerialInterface,
    /// No 16-bit divisor stands for the rate: 0, above what a 16-bit divisor reaches, or below
    /// the part's floor.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    NoBaudDivisor {
        /// The rate asked for.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        bits_per_second: u32,
    },
    /// The line settings are not ones the vendor families define.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    LineSettings(crate::vendor_serial::LineSettingsError),
}

impl From<DescriptorError> for Cp210xError {
    /// The configuration's own refusal, as [`Cp210xError::Descriptor`].
    fn from(refusal: DescriptorError) -> Cp210xError {
        Cp210xError::Descriptor(refusal)
    }
}

impl From<crate::vendor_serial::LineSettingsError> for Cp210xError {
    /// The line setting's own refusal, as [`Cp210xError::LineSettings`].
    fn from(refusal: crate::vendor_serial::LineSettingsError) -> Cp210xError {
        Cp210xError::LineSettings(refusal)
    }
}

/// One line in lower case with no closing period, naming the field a variant carries.
impl core::fmt::Display for Cp210xError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Descriptor(refusal) => refusal.fmt(f),
            Self::NotCp210x => f.write_str("not a CP210x serial adapter"),
            Self::NoSerialInterface => {
                f.write_str("no vendor interface with a bulk in and a bulk out endpoint")
            }
            Self::NoBaudDivisor { bits_per_second } => {
                write!(f, "no divisor for {bits_per_second} bits per second")
            }
            Self::LineSettings(refusal) => refusal.fmt(f),
        }
    }
}

impl core::error::Error for Cp210xError {}

/// **A `CP210x` serial adapter: its interface and its bulk endpoints.** Only [`find`] builds one.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct Serial {
    configuration: u8,
    interface: u8,
    bulk_in_endpoint: u8,
    bulk_in_maximum_packet_size_bytes: u16,
    bulk_out_endpoint: u8,
    bulk_out_maximum_packet_size_bytes: u16,
}

impl Serial {
    /// The `bConfigurationValue` to select with `SET_CONFIGURATION`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn configuration_value(&self) -> u8 {
        self.configuration
    }

    /// The interface number, which every request carries as `wIndex`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn interface(&self) -> u8 {
        self.interface
    }

    /// The bulk `IN` endpoint's number and direction, with the reserved bits cleared.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn bulk_in_endpoint(&self) -> u8 {
        self.bulk_in_endpoint
    }

    /// The bulk `IN` endpoint's packet size in bytes.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn bulk_in_maximum_packet_size_bytes(&self) -> u16 {
        self.bulk_in_maximum_packet_size_bytes
    }

    /// The bulk `OUT` endpoint's number and direction, with the reserved bits cleared.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn bulk_out_endpoint(&self) -> u8 {
        self.bulk_out_endpoint
    }

    /// The bulk `OUT` endpoint's packet size in bytes.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn bulk_out_maximum_packet_size_bytes(&self) -> u16 {
        self.bulk_out_maximum_packet_size_bytes
    }

    /// **`CP210X_IFC_ENABLE`, on this adapter**: turns the part on or off.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn enable_uart(&self, enabled: bool) -> SetupPacket {
        self.request(
            Direction::HostToDevice,
            INTERFACE_ENABLE,
            if enabled { UART_ENABLE } else { UART_DISABLE },
            0,
        )
    }

    /// **`CP210X_SET_BAUDDIV`, on this adapter**: the 16-bit divisor [`divisor`] computes for the
    /// rate.
    ///
    /// # Errors
    ///
    /// [`Cp210xError::NoBaudDivisor`] for a rate with no 16-bit divisor.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn set_baud_divisor(&self, bits_per_second: u32) -> Result<SetupPacket, Cp210xError> {
        let divisor = divisor(bits_per_second)?;
        Ok(self.request(Direction::HostToDevice, SET_BAUD_DIVISOR, divisor, 0))
    }

    /// **`CP210X_SET_BAUDRATE`, on this adapter**: a four-byte data stage carries the rate in
    /// little-endian order, which [`baud_rate_data`] builds.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn set_baud_rate(&self) -> SetupPacket {
        self.request(Direction::HostToDevice, SET_BAUD_RATE, 0, 4)
    }

    /// **`CP210X_SET_LINE_CTL`, on this adapter**: the data bits, parity and stop bits packed into
    /// `wValue`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn set_line_control(&self, settings: &LineSettings) -> SetupPacket {
        self.request(
            Direction::HostToDevice,
            SET_LINE_CONTROL,
            line_control_value(settings),
            0,
        )
    }

    /// **`CP210X_SET_BREAK`, on this adapter**: a break while `break_on` is set.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn set_break(&self, break_on: bool) -> SetupPacket {
        self.request(Direction::HostToDevice, SET_BREAK, u16::from(break_on), 0)
    }

    /// **`CP210X_SET_MHS`, on this adapter**: raises or lowers the data terminal ready (DTR) and
    /// request to send (RTS) lines. Both control masks are set, so the request states both lines.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn set_control_lines(&self, lines: ControlLines) -> SetupPacket {
        // The fields do not overlap, so sums are the same as bitwise ors and the arithmetic
        // mutants are detectable.
        let value = DATA_TERMINAL_READY_CONTROL_MASK
            + REQUEST_TO_SEND_CONTROL_MASK
            + if lines.data_terminal_ready {
                u16::from(DATA_TERMINAL_READY_MASK)
            } else {
                0
            }
            + if lines.request_to_send {
                u16::from(REQUEST_TO_SEND_MASK)
            } else {
                0
            };
        self.request(Direction::HostToDevice, SET_MODEM_HANDSHAKE, value, 0)
    }

    /// **`CP210X_GET_MDMSTS`, on this adapter**: the part answers one byte, which
    /// [`ModemStatus::parse`] reads.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn get_modem_status(&self) -> SetupPacket {
        self.request(
            Direction::DeviceToHost,
            GET_MODEM_STATUS,
            0,
            MODEM_STATUS_BYTES as u16,
        )
    }

    /// **`CP210X_GET_FLOW`, on this adapter**: the part answers the 16 bytes of [`FlowControl`],
    /// which [`FlowControl::parse`] reads.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn get_flow_control(&self) -> SetupPacket {
        self.request(
            Direction::DeviceToHost,
            GET_FLOW_CONTROL,
            0,
            FLOW_CONTROL_BYTES as u16,
        )
    }

    /// **`CP210X_SET_FLOW`, on this adapter**: the data stage is the 16 bytes
    /// [`FlowControl::to_le_bytes`] builds.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn set_flow_control(&self) -> SetupPacket {
        self.request(
            Direction::HostToDevice,
            SET_FLOW_CONTROL,
            0,
            FLOW_CONTROL_BYTES as u16,
        )
    }

    /// A vendor request to this interface, in `direction`.
    const fn request(
        &self,
        direction: Direction,
        request: u8,
        value: u16,
        length_bytes: u16,
    ) -> SetupPacket {
        SetupPacket {
            request_type: request_type(direction),
            request,
            value,
            index: self.interface as u16,
            length_bytes,
        }
    }
}

/// A vendor request to an interface: `0x41` when writing and `0xc1` when reading.
const fn request_type(direction: Direction) -> RequestType {
    RequestType::new(direction, RequestKind::Vendor, Recipient::Interface)
}

/// The `wValue` mask of the data terminal ready line, `CONTROL_WRITE_DTR`.
const DATA_TERMINAL_READY_CONTROL_MASK: u16 = 0x0100;
/// The `wValue` mask of the request to send line, `CONTROL_WRITE_RTS`.
const REQUEST_TO_SEND_CONTROL_MASK: u16 = 0x0200;

/// **The four bytes of a `SET_BAUDRATE` data stage**: the rate in little-endian order.
///
/// # Examples
///
/// ```
/// use universal_serial_bus_host::vendor_serial::cp210x::baud_rate_data;
///
/// assert_eq!(baud_rate_data(115_200), [0x00, 0xc2, 0x01, 0x00]);
/// ```
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[must_use]
pub const fn baud_rate_data(bits_per_second: u32) -> [u8; 4] {
    bits_per_second.to_le_bytes()
}

/// **The 16-bit divisor for `bits_per_second`**: 3,686,400 divided by the rate, rounded to the
/// nearest integer, which is the divisor AN205's generator takes.
///
/// # Errors
///
/// [`Cp210xError::NoBaudDivisor`] for 0, a rate above
/// [`BAUD_RATE_GENERATOR_HERTZ`], whose divisor would be 0, or a rate below the one whose divisor
/// would pass 16 bits.
///
/// # Examples
///
/// The exact divisors of the common rates:
/// ```
/// use universal_serial_bus_host::vendor_serial::cp210x::divisor;
///
/// assert_eq!(divisor(9600).unwrap(), 384);
/// assert_eq!(divisor(115_200).unwrap(), 32);
/// assert_eq!(divisor(921_600).unwrap(), 4);
/// assert!(divisor(0).is_err());
/// ```
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub fn divisor(bits_per_second: u32) -> Result<u16, Cp210xError> {
    if bits_per_second == 0 || bits_per_second > BAUD_RATE_GENERATOR_HERTZ {
        return Err(Cp210xError::NoBaudDivisor { bits_per_second });
    }
    let divisor = (u64::from(BAUD_RATE_GENERATOR_HERTZ) + u64::from(bits_per_second) / 2)
        / u64::from(bits_per_second);
    u16::try_from(divisor).map_err(|_| Cp210xError::NoBaudDivisor { bits_per_second })
}

/// **The rate AN205's Table 1 says a CP2101, CP2102 or CP2103 reaches for `bits_per_second`**,
/// which is the rate the part's generator quantizes the request to. A request above 576,000
/// reaches 921,600.
///
/// AN205 gives no name to the lookup; the function is named for what it answers.
///
/// # Examples
///
/// ```
/// use universal_serial_bus_host::vendor_serial::cp210x::reached_bits_per_second;
///
/// assert_eq!(reached_bits_per_second(9600), 9600);
/// assert_eq!(reached_bits_per_second(9601), 9600);
/// assert_eq!(reached_bits_per_second(1_000_000), 921_600);
/// ```
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[must_use]
pub fn reached_bits_per_second(bits_per_second: u32) -> u32 {
    /// (the highest rate in a setpoint's actual range, the rate the setpoint names).
    const TABLE: [(u32, u32); 29] = [
        (300, 300),
        (600, 600),
        (1200, 1200),
        (1800, 1800),
        (2400, 2400),
        (4000, 4000),
        (4803, 4800),
        (7207, 7200),
        (9612, 9600),
        (14_428, 14_400),
        (16_062, 16_000),
        (19_250, 19_200),
        (28_912, 28_800),
        (38_601, 38_400),
        (51_558, 51_200),
        (56_280, 56_000),
        (58_053, 57_600),
        (64_111, 64_000),
        (77_608, 76_800),
        (117_028, 115_200),
        (129_347, 128_000),
        (156_868, 153_600),
        (237_832, 230_400),
        (254_234, 250_000),
        (273_066, 256_000),
        (491_520, 460_800),
        (567_138, 500_000),
        (670_254, 576_000),
        (u32::MAX, 921_600),
    ];
    for (highest_actual, actual) in TABLE {
        if bits_per_second <= highest_actual {
            return actual;
        }
    }
    921_600
}

/// **The `wValue` of `SET_LINE_CTL` for `settings`**: the data bits in bits 11:8, the parity in
/// bits 6:4 and the stop bits in bits 3:0.
fn line_control_value(settings: &LineSettings) -> u16 {
    let parity = match settings.parity() {
        Parity::None => 0x0000,
        Parity::Odd => 0x0010,
        Parity::Even => 0x0020,
        Parity::Mark => 0x0030,
        Parity::Space => 0x0040,
    };
    let stop_bits = match settings.stop_bits() {
        StopBits::One => 0x0000,
        StopBits::OneAndAHalf => 0x0001,
        StopBits::Two => 0x0002,
    };
    (u16::from(settings.data_bits()) << 8) + parity + stop_bits
}

/// **The 16 bytes of `GET_FLOW` and `SET_FLOW`**, which state the handshake, the control lines,
/// the XON and XOFF limits and the special characters.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlowControl {
    /// `ulControlHandshake`, little-endian.
    control_handshake: u32,
    /// `ulFlowReplace`, little-endian.
    flow_replace: u32,
    /// `ulXonLimit`, little-endian.
    xon_limit: u32,
    /// `ulXoffLimit`, little-endian.
    xoff_limit: u32,
}

/// **Why 16 bytes are not a `CP210x` flow control block.** Only a length can be wrong: every bit of
/// the four words is defined.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum FlowControlError {
    /// Not [`FLOW_CONTROL_BYTES`] bytes.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    WrongLength {
        /// How many bytes there were.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        received_length_bytes: usize,
    },
}

/// One line in lower case with no closing period, naming the length that broke the rule.
impl core::fmt::Display for FlowControlError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::WrongLength {
                received_length_bytes,
            } => write!(
                f,
                "a flow control block of {received_length_bytes} bytes, not 16"
            ),
        }
    }
}

impl core::error::Error for FlowControlError {}

impl FlowControl {
    /// The flow control block for `lines`, with hardware request to send and clear to send (CTS), or software XON and XOFF, as
    /// AN571 lays the block out: a CTS handshake leaves RTS to the handshake, and no handshake
    /// leaves RTS as a static line.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub fn new(lines: ControlLines, hardware: bool, software: bool) -> FlowControl {
        let mut control_handshake = 0u32;
        let mut flow_replace = 0u32;
        if lines.data_terminal_ready {
            control_handshake |= 0x0000_0001;
        }
        if hardware {
            control_handshake |= 0x0000_0008;
            flow_replace |= 0x0000_0080;
        } else if lines.request_to_send {
            flow_replace |= 0x0000_0040;
        }
        let mut xon_limit = 0;
        let mut xoff_limit = 0;
        if software {
            flow_replace |= 0x0000_0003;
            xon_limit = 128;
            xoff_limit = 128;
        }
        FlowControl {
            control_handshake,
            flow_replace,
            xon_limit,
            xoff_limit,
        }
    }

    /// Read the 16 bytes a `GET_FLOW` reply carries.
    ///
    /// # Errors
    ///
    /// [`FlowControlError::WrongLength`] for any length but 16.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn parse(bytes: &[u8]) -> Result<FlowControl, FlowControlError> {
        let &[
            control_handshake_0,
            control_handshake_1,
            control_handshake_2,
            control_handshake_3,
            flow_replace_0,
            flow_replace_1,
            flow_replace_2,
            flow_replace_3,
            xon_limit_0,
            xon_limit_1,
            xon_limit_2,
            xon_limit_3,
            xoff_limit_0,
            xoff_limit_1,
            xoff_limit_2,
            xoff_limit_3,
        ] = bytes
        else {
            return Err(FlowControlError::WrongLength {
                received_length_bytes: bytes.len(),
            });
        };
        Ok(FlowControl {
            control_handshake: u32::from_le_bytes([
                control_handshake_0,
                control_handshake_1,
                control_handshake_2,
                control_handshake_3,
            ]),
            flow_replace: u32::from_le_bytes([
                flow_replace_0,
                flow_replace_1,
                flow_replace_2,
                flow_replace_3,
            ]),
            xon_limit: u32::from_le_bytes([xon_limit_0, xon_limit_1, xon_limit_2, xon_limit_3]),
            xoff_limit: u32::from_le_bytes([
                xoff_limit_0,
                xoff_limit_1,
                xoff_limit_2,
                xoff_limit_3,
            ]),
        })
    }

    /// The 16 bytes of a `SET_FLOW` data stage.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub fn to_le_bytes(&self) -> [u8; FLOW_CONTROL_BYTES] {
        let mut bytes = [0u8; FLOW_CONTROL_BYTES];
        bytes[0..4].copy_from_slice(&self.control_handshake.to_le_bytes());
        bytes[4..8].copy_from_slice(&self.flow_replace.to_le_bytes());
        bytes[8..12].copy_from_slice(&self.xon_limit.to_le_bytes());
        bytes[12..16].copy_from_slice(&self.xoff_limit.to_le_bytes());
        bytes
    }

    /// `ulControlHandshake`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn control_handshake(&self) -> u32 {
        self.control_handshake
    }

    /// `ulFlowReplace`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn flow_replace(&self) -> u32 {
        self.flow_replace
    }

    /// `ulXonLimit`, counted in characters: the receive queue level below which the sender is told
    /// to resume, in the 16-byte flow control block of Silicon Labs' AN571.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "ulXonLimit")]
    #[must_use]
    pub const fn xon_limit_characters(&self) -> u32 {
        self.xon_limit
    }

    /// `ulXoffLimit`, counted in characters: the receive queue level at which the sender is told
    /// to stop, in the 16-byte flow control block of Silicon Labs' AN571.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "ulXoffLimit")]
    #[must_use]
    pub const fn xoff_limit_characters(&self) -> u32 {
        self.xoff_limit
    }

    /// Whether the part runs a CTS handshake.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn has_hardware_flow_control(&self) -> bool {
        self.control_handshake & 0x0000_0008 != 0
    }

    /// Whether the part runs the XON and XOFF handshake.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn has_software_flow_control(&self) -> bool {
        self.flow_replace & 0x0000_0003 == 0x0000_0003
    }
}

/// **The one byte `GET_MDMSTS` answers**: the six control and modem lines, with bits 3 and 2
/// reserved.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModemStatus {
    status: u8,
}

/// **Why a reply is not a `CP210x` modem status**: a length other than one, or a reserved bit.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ModemStatusError {
    /// Not [`MODEM_STATUS_BYTES`] byte.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    WrongLength {
        /// How many bytes there were.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        received_length_bytes: usize,
    },
    /// Bits 3 or 2 set, which the part does not define.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    ReservedBits {
        /// The byte.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        status: u8,
    },
}

/// One line in lower case with no closing period, naming the value that broke the rule.
impl core::fmt::Display for ModemStatusError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::WrongLength {
                received_length_bytes,
            } => write!(f, "a modem status of {received_length_bytes} bytes, not 1"),
            Self::ReservedBits { status } => {
                write!(f, "modem status 0x{status:02x} sets a reserved bit")
            }
        }
    }
}

impl core::error::Error for ModemStatusError {}

impl ModemStatus {
    /// Read the one byte a `GET_MDMSTS` reply carries.
    ///
    /// # Errors
    ///
    /// [`ModemStatusError::WrongLength`] for any length but one, and
    /// [`ModemStatusError::ReservedBits`] for a byte with bits 3 or 2 set.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::vendor_serial::cp210x::ModemStatus;
    ///
    /// let status = ModemStatus::parse(&[0x11]).unwrap();
    /// assert!(status.has_data_terminal_ready() && status.has_clear_to_send());
    /// assert!(ModemStatus::parse(&[0x04]).is_err());
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn parse(bytes: &[u8]) -> Result<ModemStatus, ModemStatusError> {
        let &[status] = bytes else {
            return Err(ModemStatusError::WrongLength {
                received_length_bytes: bytes.len(),
            });
        };
        if status & 0x0c != 0 {
            return Err(ModemStatusError::ReservedBits { status });
        }
        Ok(ModemStatus { status })
    }

    /// The byte as the part sent it.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn status(&self) -> u8 {
        self.status
    }

    /// Whether the part holds data terminal ready.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn has_data_terminal_ready(&self) -> bool {
        self.status & DATA_TERMINAL_READY_MASK != 0
    }

    /// Whether the part holds request to send.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn has_request_to_send(&self) -> bool {
        self.status & REQUEST_TO_SEND_MASK != 0
    }

    /// Whether clear to send is asserted.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn has_clear_to_send(&self) -> bool {
        self.status & CLEAR_TO_SEND_MASK != 0
    }

    /// Whether data set ready is asserted.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn has_data_set_ready(&self) -> bool {
        self.status & DATA_SET_READY_MASK != 0
    }

    /// Whether the ring indicator is asserted.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn has_ring_indicator(&self) -> bool {
        self.status & RING_INDICATOR_MASK != 0
    }

    /// Whether the carrier is detected.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn has_carrier_detect(&self) -> bool {
        self.status & CARRIER_DETECT_MASK != 0
    }
}

/// **Find a `CP210x` serial interface in a configuration.**
///
/// # Errors
///
/// [`Cp210xError::NotCp210x`] for a vendor and product id this module does not drive,
/// [`Cp210xError::Descriptor`] for what the walk refuses, and [`Cp210xError::NoSerialInterface`]
/// when no vendor interface holds a bulk pair.
///
/// # Examples
///
/// ```
/// use universal_serial_bus_host::vendor_serial::cp210x::find;
///
/// let configuration = [
///     9, 2, 32, 0, 1, 1, 0, 0x80, 50, // configuration 1, 32 bytes
///     9, 4, 0, 0, 2, 0xff, 0, 0, 0, // interface 0: vendor specific, two endpoints
///     7, 5, 0x82, 2, 64, 0, 0, // endpoint 2 `IN`, bulk
///     7, 5, 0x02, 2, 64, 0, 0, // endpoint 2 `OUT`, bulk
/// ];
/// let serial = find(0x10c4, 0xea60, &configuration).unwrap();
/// assert_eq!(serial.interface(), 0);
/// assert_eq!(serial.bulk_in_endpoint(), 0x82);
/// ```
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub fn find(vendor_id: u16, product_id: u16, configuration: &[u8]) -> Result<Serial, Cp210xError> {
    if !is_serial_adapter(vendor_id, product_id) {
        return Err(Cp210xError::NotCp210x);
    }
    let Some(found) = find_serial_interface(configuration)? else {
        return Err(Cp210xError::NoSerialInterface);
    };
    Ok(Serial {
        configuration: found.configuration(),
        interface: found.interface(),
        bulk_in_endpoint: found.bulk_in_endpoint(),
        bulk_in_maximum_packet_size_bytes: found.bulk_in_maximum_packet_size_bytes(),
        bulk_out_endpoint: found.bulk_out_endpoint(),
        bulk_out_maximum_packet_size_bytes: found.bulk_out_maximum_packet_size_bytes(),
    })
}

#[cfg(test)]
mod tests {
    extern crate std;
    use std::string::ToString;

    use super::*;

    /// A CP2102 interface: vendor class, one bulk pair.
    const SERIAL: [u8; 32] = [
        9, 2, 32, 0, 1, 1, 0, 0x80, 50, //
        9, 4, 0, 0, 2, 0xff, 0, 0, 0, //
        7, 5, 0x82, 2, 64, 0, 0, //
        7, 5, 0x02, 2, 64, 0, 0,
    ];

    #[test]
    fn the_finder_answers_the_interface() {
        let serial = find(0x10c4, 0xea60, &SERIAL).unwrap();
        assert_eq!(serial.configuration_value(), 1);
        assert_eq!(serial.interface(), 0);
        assert_eq!(serial.bulk_in_endpoint(), 0x82);
        assert_eq!(serial.bulk_in_maximum_packet_size_bytes(), 64);
        assert_eq!(serial.bulk_out_endpoint(), 0x02);
        assert_eq!(serial.bulk_out_maximum_packet_size_bytes(), 64);
    }

    #[test]
    fn the_finder_refuses_another_vendor_and_no_pair() {
        assert_eq!(find(0x0403, 0x6001, &SERIAL), Err(Cp210xError::NotCp210x));
        let mut configuration = SERIAL;
        configuration[14] = 0x03;
        assert_eq!(
            find(0x10c4, 0xea60, &configuration),
            Err(Cp210xError::NoSerialInterface)
        );
        let mut configuration = SERIAL;
        configuration[19] = 3;
        assert_eq!(
            find(0x10c4, 0xea60, &configuration),
            Err(Cp210xError::NoSerialInterface)
        );
    }

    #[test]
    fn every_published_product_id_is_a_cp210x_adapter() {
        for product_id in PRODUCT_IDS {
            assert!(
                is_serial_adapter(VENDOR_ID, product_id),
                "{product_id:#06x}"
            );
            assert_eq!(
                crate::vendor_serial::Family::of(VENDOR_ID, product_id),
                Some(crate::vendor_serial::Family::Cp210x)
            );
        }
        assert!(!is_serial_adapter(VENDOR_ID, 0xea62));
        assert!(!is_serial_adapter(0x0403, 0xea60));
    }

    #[test]
    fn the_divisor_matches_the_generator_s_exact_table() {
        for (bits_per_second, expected) in [
            (300u32, 12_288u16),
            (600, 6144),
            (1200, 3072),
            (2400, 1536),
            (4800, 768),
            (9600, 384),
            (19_200, 192),
            (38_400, 96),
            (57_600, 64),
            (115_200, 32),
            (230_400, 16),
            (460_800, 8),
            (921_600, 4),
        ] {
            assert_eq!(divisor(bits_per_second).unwrap(), expected);
        }
        // A rate with no exact divisor rounds to the nearest one.
        assert_eq!(divisor(7_200).unwrap(), 512);
        // The rounding term matters for an odd rate.
        assert_eq!(divisor(9601).unwrap(), 384);
        // The generator's own rate takes divisor 1, the top of the range.
        assert_eq!(divisor(BAUD_RATE_GENERATOR_HERTZ).unwrap(), 1);
    }

    #[test]
    fn the_divisor_refuses_a_rate_with_no_sixteen_bit_divisor() {
        for bits_per_second in [0, 1, BAUD_RATE_GENERATOR_HERTZ + 1, u32::MAX] {
            assert_eq!(
                divisor(bits_per_second),
                Err(Cp210xError::NoBaudDivisor { bits_per_second })
            );
        }
        // The lowest rate a 16-bit divisor reaches: 3,686,400 / 65,535 is 56.25, so 57 is the
        // floor and 56 has no divisor.
        assert!(divisor(57).is_ok());
        assert!(divisor(56).is_err());
    }

    #[test]
    fn the_an205_table_is_the_vendor_s() {
        for (bits_per_second, actual) in [
            (300u32, 300u32),
            (4800, 4800),
            (4801, 4800),
            (4804, 7200),
            (9600, 9600),
            (9601, 9600),
            (9613, 14_400),
            (115_200, 115_200),
            (100_000_000, 921_600),
            (1_000_000, 921_600),
        ] {
            assert_eq!(
                reached_bits_per_second(bits_per_second),
                actual,
                "{bits_per_second}"
            );
        }
        // Every requested rate in the table answers its own rate.
        for requested in [
            300u32, 600, 1200, 1800, 2400, 4000, 4800, 7200, 9600, 14_400, 16_000, 19_200, 28_800,
            38_400, 51_200, 56_000, 57_600, 64_000, 76_800, 115_200, 128_000, 153_600, 230_400,
            250_000, 256_000, 460_800, 500_000, 576_000, 921_600,
        ] {
            assert_eq!(reached_bits_per_second(requested), requested);
        }
    }

    #[test]
    fn the_line_control_is_laid_out_as_the_part_takes_it() {
        let value = |data_bits, parity, stop_bits| {
            line_control_value(&LineSettings::new(data_bits, parity, stop_bits).unwrap())
        };
        assert_eq!(value(8, Parity::None, StopBits::One), 0x0800);
        assert_eq!(value(7, Parity::Odd, StopBits::Two), 0x0712);
        assert_eq!(value(5, Parity::Even, StopBits::One), 0x0520);
        assert_eq!(value(6, Parity::Mark, StopBits::OneAndAHalf), 0x0631);
        assert_eq!(value(8, Parity::Space, StopBits::One), 0x0840);
        for data_bits in 5..=8 {
            for parity in [
                Parity::None,
                Parity::Odd,
                Parity::Even,
                Parity::Mark,
                Parity::Space,
            ] {
                for stop_bits in [StopBits::One, StopBits::OneAndAHalf, StopBits::Two] {
                    let packed = value(data_bits, parity, stop_bits);
                    assert_eq!(packed & DATA_BITS_MASK, u16::from(data_bits) << 8);
                }
            }
        }
    }

    #[test]
    fn the_requests_are_laid_out_as_the_vendor_requests_are() {
        let serial = find(0x10c4, 0xea60, &SERIAL).unwrap();
        assert_eq!(
            serial.enable_uart(true).to_le_bytes(),
            [0x41, 0x00, 1, 0, 0, 0, 0, 0]
        );
        assert_eq!(
            serial.enable_uart(false).to_le_bytes(),
            [0x41, 0x00, 0, 0, 0, 0, 0, 0]
        );
        assert_eq!(
            serial.set_baud_divisor(9600).unwrap().to_le_bytes(),
            [0x41, 0x01, 0x80, 0x01, 0, 0, 0, 0]
        );
        assert_eq!(
            serial.set_baud_rate().to_le_bytes(),
            [0x41, 0x1e, 0, 0, 0, 0, 4, 0]
        );
        assert_eq!(baud_rate_data(115_200), [0x00, 0xc2, 0x01, 0x00]);
        let settings = LineSettings::new(8, Parity::None, StopBits::One).unwrap();
        assert_eq!(
            serial.set_line_control(&settings).to_le_bytes(),
            [0x41, 0x03, 0x00, 0x08, 0, 0, 0, 0]
        );
        assert_eq!(
            serial.set_break(true).to_le_bytes(),
            [0x41, 0x05, 1, 0, 0, 0, 0, 0]
        );
        assert_eq!(
            serial.set_break(false).to_le_bytes(),
            [0x41, 0x05, 0, 0, 0, 0, 0, 0]
        );
        assert_eq!(
            serial
                .set_control_lines(ControlLines {
                    data_terminal_ready: true,
                    request_to_send: false,
                })
                .to_le_bytes(),
            [0x41, 0x07, 0x01, 0x03, 0, 0, 0, 0]
        );
        assert_eq!(
            serial
                .set_control_lines(ControlLines {
                    data_terminal_ready: false,
                    request_to_send: true,
                })
                .to_le_bytes(),
            [0x41, 0x07, 0x02, 0x03, 0, 0, 0, 0]
        );
        assert_eq!(
            serial.get_modem_status().to_le_bytes(),
            [0xc1, 0x08, 0, 0, 0, 0, 1, 0]
        );
        assert_eq!(
            serial.get_flow_control().to_le_bytes(),
            [0xc1, 0x14, 0, 0, 0, 0, 16, 0]
        );
        assert_eq!(
            serial.set_flow_control().to_le_bytes(),
            [0x41, 0x13, 0, 0, 0, 0, 16, 0]
        );
    }

    #[test]
    fn the_flow_control_round_trips_and_sets_the_handshake() {
        let block = FlowControl::new(
            ControlLines {
                data_terminal_ready: true,
                request_to_send: true,
            },
            true,
            false,
        );
        assert_eq!(block.control_handshake(), 0x0000_0009);
        assert_eq!(block.flow_replace(), 0x0000_0080);
        assert!(block.has_hardware_flow_control());
        assert!(!block.has_software_flow_control());
        let bytes = block.to_le_bytes();
        assert_eq!(FlowControl::parse(&bytes), Ok(block));
        assert_eq!(
            FlowControl::parse(&bytes[..15]),
            Err(FlowControlError::WrongLength {
                received_length_bytes: 15
            })
        );
        let block = FlowControl::new(ControlLines::default(), false, true);
        assert_eq!(block.flow_replace(), 0x0000_0003);
        assert_eq!(
            (block.xon_limit_characters(), block.xoff_limit_characters()),
            (128, 128)
        );
        assert!(block.has_software_flow_control());
        assert!(!block.has_hardware_flow_control());
        let one_direction = FlowControl {
            control_handshake: 0,
            flow_replace: 1,
            xon_limit: 0,
            xoff_limit: 0,
        };
        assert!(!one_direction.has_software_flow_control());
        let block = FlowControl::new(
            ControlLines {
                data_terminal_ready: false,
                request_to_send: false,
            },
            false,
            false,
        );
        assert_eq!(block, FlowControl::parse(&[0; 16]).unwrap());
        assert_eq!(block.to_le_bytes(), [0; 16]);
    }

    #[test]
    fn the_modem_status_reads_each_line_and_refuses_a_reserved_bit() {
        let readers: [fn(&ModemStatus) -> bool; 6] = [
            ModemStatus::has_data_terminal_ready,
            ModemStatus::has_request_to_send,
            ModemStatus::has_clear_to_send,
            ModemStatus::has_data_set_ready,
            ModemStatus::has_ring_indicator,
            ModemStatus::has_carrier_detect,
        ];
        for (index, bit) in [0x01u8, 0x02, 0x10, 0x20, 0x40, 0x80]
            .into_iter()
            .enumerate()
        {
            let status = ModemStatus::parse(&[bit]).unwrap();
            assert_eq!(status.status(), bit);
            for (other, read) in readers.iter().enumerate() {
                assert_eq!(read(&status), other == index, "bit {bit}, reader {other}");
            }
        }
        for status in [0x04, 0x08, 0x0c, 0xff] {
            assert_eq!(
                ModemStatus::parse(&[status]),
                Err(ModemStatusError::ReservedBits { status })
            );
        }
        for length in [0, 2] {
            let bytes = [0u8; 2];
            assert_eq!(
                ModemStatus::parse(&bytes[..length]),
                Err(ModemStatusError::WrongLength {
                    received_length_bytes: length
                })
            );
        }
    }

    #[test]
    fn the_refusals_print_one_line_each() {
        assert_eq!(
            Cp210xError::NotCp210x.to_string(),
            "not a CP210x serial adapter"
        );
        assert_eq!(
            Cp210xError::NoSerialInterface.to_string(),
            "no vendor interface with a bulk in and a bulk out endpoint"
        );
        assert_eq!(
            Cp210xError::NoBaudDivisor { bits_per_second: 0 }.to_string(),
            "no divisor for 0 bits per second"
        );
        assert_eq!(
            FlowControlError::WrongLength {
                received_length_bytes: 3
            }
            .to_string(),
            "a flow control block of 3 bytes, not 16"
        );
        assert_eq!(
            ModemStatusError::WrongLength {
                received_length_bytes: 0
            }
            .to_string(),
            "a modem status of 0 bytes, not 1"
        );
        assert_eq!(
            ModemStatusError::ReservedBits { status: 0x04 }.to_string(),
            "modem status 0x04 sets a reserved bit"
        );
    }
}

#[cfg(kani)]
mod verification {
    use super::{
        ControlLines, FlowControl, LineSettings, ModemStatus, Parity, Serial, StopBits, divisor,
        find, line_control_value, reached_bits_per_second,
    };
    use crate::vendor_serial::LineSettingsError;

    /// Falsification: replayable `falsifications/vendor_serial.cp210x.verification.the_divisor_is_total_and_matches_the_vendor_s_table.patch`
    /// **The divisor is total and matches the vendor's table**: for every rate, the arithmetic
    /// never panics, refuses 0 and the rates whose divisor leaves 16 bits, and answers 3,686,400
    /// divided by the rate for the table's exact rates. AN205's mapping answers the published rate
    /// for each entry and the lower entry's rate between them.
    #[kani::proof]
    fn the_divisor_is_total_and_matches_the_vendor_s_table() {
        let bits_per_second: u32 = kani::any();
        if let Ok(divisor) = divisor(bits_per_second) {
            assert!(bits_per_second != 0);
            assert!(
                u64::from(divisor) * u64::from(bits_per_second) + u64::from(bits_per_second) / 2
                    >= u64::from(super::BAUD_RATE_GENERATOR_HERTZ),
                "the rounded quotient"
            );
        }
        for (rate, expected) in [
            (300u32, 12_288u16),
            (600, 6144),
            (1200, 3072),
            (2400, 1536),
            (4800, 768),
            (9600, 384),
            (19_200, 192),
            (38_400, 96),
            (57_600, 64),
            (115_200, 32),
            (230_400, 16),
            (460_800, 8),
            (921_600, 4),
        ] {
            assert!(divisor(rate).unwrap() == expected, "the exact table");
        }
        for (requested, actual) in [
            (300u32, 300u32),
            (4801, 4800),
            (9600, 9600),
            (14_428, 14_400),
            (115_200, 115_200),
            (567_138, 500_000),
            (921_600, 921_600),
            (1_000_000, 921_600),
        ] {
            assert!(
                reached_bits_per_second(requested) == actual,
                "the vendor's table"
            );
        }
        kani::cover!(divisor(9600).is_ok());
    }

    /// Falsification: replayable `falsifications/vendor_serial.cp210x.verification.the_line_control_and_requests_are_laid_out_as_the_part_takes_them.patch`
    /// **The line control and requests are laid out as the part takes them**: for every settings
    /// value, the data bits are in bits 11:8, the parity in bits 6:4 and the stop bits in bits
    /// 3:0, and no bit outside those masks is set. Every request is a vendor request to the
    /// interface, with the interface in `wIndex`.
    #[kani::proof]
    fn the_line_control_and_requests_are_laid_out_as_the_part_takes_them() {
        let data_bits: u8 = kani::any();
        kani::assume((5..=8).contains(&data_bits));
        let parity = match kani::any::<u8>() % 5 {
            0 => Parity::None,
            1 => Parity::Odd,
            2 => Parity::Even,
            3 => Parity::Mark,
            _ => Parity::Space,
        };
        let stop_bits = match kani::any::<u8>() % 3 {
            0 => StopBits::One,
            1 => StopBits::OneAndAHalf,
            _ => StopBits::Two,
        };
        let settings = LineSettings::new(data_bits, parity, stop_bits).unwrap();
        let value = line_control_value(&settings);
        assert!(value & super::DATA_BITS_MASK == u16::from(data_bits) << 8);
        assert!(value & super::PARITY_MASK < 0x50, "a defined parity");
        assert!(value & super::STOP_BITS_MASK < 3, "a defined stop code");
        assert!(
            value & !(super::DATA_BITS_MASK | super::PARITY_MASK | super::STOP_BITS_MASK) == 0,
            "no other bit"
        );
        let serial = Serial {
            configuration: 1,
            interface: 2,
            bulk_in_endpoint: 0x82,
            bulk_in_maximum_packet_size_bytes: 64,
            bulk_out_endpoint: 0x02,
            bulk_out_maximum_packet_size_bytes: 64,
        };
        let packet = serial.set_line_control(&settings);
        assert!(packet.request_type.get() == 0x41);
        assert!(packet.value == value && packet.index == 2 && packet.length_bytes == 0);
        assert!(serial.set_baud_rate().length_bytes == 4);
        assert!(serial.get_modem_status().length_bytes == 1);
        assert!(serial.get_flow_control().length_bytes == 16);
        assert!(serial.set_flow_control().length_bytes == 16);
        kani::cover!(value == 0x0800);
    }

    /// Falsification: replayable `falsifications/vendor_serial.cp210x.verification.the_status_reader_is_total_and_reads_each_line.patch`
    /// **The status reader is total and reads each line**: for every byte string of up to two
    /// bytes, `ModemStatus::parse` accepts only one byte with bits 3 and 2 clear, and each line
    /// reads its own bit and no other.
    #[kani::proof]
    fn the_status_reader_is_total_and_reads_each_line() {
        let bytes: [u8; 2] = kani::any();
        let len: usize = kani::any();
        kani::assume(len <= bytes.len());
        if let Ok(status) = ModemStatus::parse(&bytes[..len]) {
            assert!(len == 1, "one byte");
            assert!(bytes[0] & 0x0c == 0, "no reserved bit");
            assert!(status.has_data_terminal_ready() == (bytes[0] & 0x01 != 0));
            assert!(status.has_request_to_send() == (bytes[0] & 0x02 != 0));
            assert!(status.has_clear_to_send() == (bytes[0] & 0x10 != 0));
            assert!(status.has_data_set_ready() == (bytes[0] & 0x20 != 0));
            assert!(status.has_ring_indicator() == (bytes[0] & 0x40 != 0));
            assert!(status.has_carrier_detect() == (bytes[0] & 0x80 != 0));
        } else if len == 1 {
            assert!(bytes[0] & 0x0c != 0, "a reserved bit");
        } else {
            assert!(len != 1, "only one byte is read");
        }
        kani::cover!(len == 1);
    }

    /// Falsification: replayable `falsifications/vendor_serial.cp210x.verification.the_flow_control_round_trips.patch`
    /// **The flow control block round trips**: for every pair of line states and both handshakes,
    /// the 16 bytes parse back to the same four words, and the handshake bits say what the block
    /// holds.
    #[kani::proof]
    fn the_flow_control_round_trips() {
        let data_terminal_ready: bool = kani::any();
        let request_to_send: bool = kani::any();
        let hardware: bool = kani::any();
        let software: bool = kani::any();
        let block = FlowControl::new(
            ControlLines {
                data_terminal_ready,
                request_to_send,
            },
            hardware,
            software,
        );
        let bytes = block.to_le_bytes();
        assert!(bytes.len() == 16);
        let read = FlowControl::parse(&bytes).unwrap();
        assert!(read.control_handshake() == block.control_handshake());
        assert!(read.flow_replace() == block.flow_replace());
        assert!(read.xon_limit_characters() == block.xon_limit_characters());
        assert!(read.xoff_limit_characters() == block.xoff_limit_characters());
        assert!(read.has_hardware_flow_control() == hardware);
        assert!(read.has_software_flow_control() == software);
        if hardware {
            assert!(read.control_handshake() & 0x0008 != 0, "the CTS handshake");
            assert!(read.flow_replace() & 0x0080 != 0, "RTS to the handshake");
        } else {
            assert!(read.control_handshake() & 0x0008 == 0, "no CTS handshake");
            assert!(
                read.flow_replace() & 0x0040 == if request_to_send { 0x0040 } else { 0 },
                "RTS as a static line"
            );
        }
        if software {
            assert!(read.xon_limit_characters() == 128 && read.xoff_limit_characters() == 128);
            assert!(read.flow_replace() & 0x0003 == 0x0003, "both directions");
        } else {
            assert!(read.xon_limit_characters() == 0 && read.xoff_limit_characters() == 0);
            assert!(read.flow_replace() & 0x0003 == 0, "no XON or XOFF");
        }
        assert!(
            read.control_handshake() & 0x0001 == if data_terminal_ready { 0x0001 } else { 0 },
            "data terminal ready"
        );
        kani::cover!(block.has_hardware_flow_control());
    }

    /// Falsification: replayable `falsifications/vendor_serial.cp210x.verification.the_match_is_total_and_accepts_only_a_bulk_pair.patch`
    /// **The match is total and accepts only a bulk pair**: for every 32-byte configuration in one
    /// interface's shape with the vendor class fixed, and every prefix of it, `find` never panics,
    /// and what it accepts holds a bulk `IN` and a bulk `OUT` endpoint, each numbered above 0 with
    /// packets of at least a byte.
    #[kani::proof]
    #[kani::unwind(8)]
    fn the_match_is_total_and_accepts_only_a_bulk_pair() {
        let mut bytes: [u8; 32] = kani::any();
        for (offset, length, kind) in [(0, 9, 2), (9, 9, 4), (18, 7, 5), (25, 7, 5)] {
            bytes[offset] = length;
            bytes[offset + 1] = kind;
        }
        bytes[14] = 0xff;
        let len: usize = kani::any();
        kani::assume(len <= bytes.len());
        let found = find(0x10c4, 0xea60, &bytes[..len]);
        if let Ok(serial) = &found {
            assert!(serial.interface() == bytes[11]);
            assert!(serial.bulk_in_endpoint() & 0x80 != 0);
            assert!(serial.bulk_in_endpoint() & 0x0f != 0);
            assert!(serial.bulk_out_endpoint() & 0x80 == 0);
            assert!(serial.bulk_out_endpoint() & 0x0f != 0);
            assert!(
                serial.bulk_in_maximum_packet_size_bytes() != 0
                    && serial.bulk_out_maximum_packet_size_bytes() != 0
            );
        } else {
            assert!(matches!(
                &found,
                Err(super::Cp210xError::Descriptor(_) | super::Cp210xError::NoSerialInterface)
            ));
        }
        kani::cover!(found.is_ok());
    }

    /// Falsification: replayable `falsifications/vendor_serial.cp210x.verification.the_line_settings_refuse_an_undefined_data_bit_count.patch`
    /// **The line settings refuse an undefined data bit count**: for every count, `LineSettings`
    /// accepts exactly 5, 6, 7 and 8, and refuses every other count with that count in the
    /// refusal.
    #[kani::proof]
    fn the_line_settings_refuse_an_undefined_data_bit_count() {
        let data_bits: u8 = kani::any();
        match LineSettings::new(data_bits, Parity::None, StopBits::One) {
            Ok(settings) => {
                assert!(settings.data_bits() == data_bits);
                assert!((5..=8).contains(&data_bits));
            }
            Err(refusal) => {
                assert!(refusal == LineSettingsError::UndefinedDataBits { data_bits });
                assert!(!(5..=8).contains(&data_bits));
            }
        }
        kani::cover!(data_bits == 8);
    }
}

#[cfg(test)]
mod accessor_tests {
    use super::*;

    /// **Each accessor of `Serial` answers its field**, each held at a value of its
    /// own.
    #[test]
    fn the_serial_accessors_answer_their_fields() {
        let value = Serial {
            configuration: 3,
            interface: 4,
            bulk_in_endpoint: 0x85,
            bulk_in_maximum_packet_size_bytes: 512,
            bulk_out_endpoint: 0x05,
            bulk_out_maximum_packet_size_bytes: 513,
        };
        assert_eq!(value.configuration_value(), 3);
        assert_eq!(value.interface(), 4);
        assert_eq!(value.bulk_in_endpoint(), 0x85);
        assert_eq!(value.bulk_in_maximum_packet_size_bytes(), 512);
        assert_eq!(value.bulk_out_endpoint(), 0x05);
        assert_eq!(value.bulk_out_maximum_packet_size_bytes(), 513);
    }

    /// **Each accessor of `FlowControl` answers the word it is named for**.
    #[test]
    fn the_flow_control_accessors_answer_their_words() {
        let value = FlowControl {
            control_handshake: 0x1111_1111,
            flow_replace: 0x2222_2222,
            xon_limit: 0x3333_3333,
            xoff_limit: 0x4444_4444,
        };
        assert_eq!(value.control_handshake(), 0x1111_1111);
        assert_eq!(value.flow_replace(), 0x2222_2222);
        assert_eq!(value.xon_limit_characters(), 0x3333_3333);
        assert_eq!(value.xoff_limit_characters(), 0x4444_4444);
    }
}
