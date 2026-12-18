//! **A serial adapter on an FTDI chip** (Future Technology Devices International (FTDI)'s FT232R
//! datasheet and application note AN232B-05, called AN232B-05 below).
//!
//! An FTDI serial part is a vendor-specific interface of class `0xff` at alternate setting 0 with a
//! bulk `IN` and a bulk `OUT` endpoint. The host sets the line with six vendor requests: reset,
//! modem control, flow control, baud rate, data characteristics and the modem status read. The
//! baud rate request carries a divisor rather than a rate, and the divisor's arithmetic depends on
//! the chip's clock: the FT232B, FT2232D, FT232R and FT-X series divide 48 MHz, and the FT232H,
//! FT2232H and FT4232H divide 120 MHz with ten-bit sampling.
//!
//! Every bulk `IN` transfer starts with two status bytes, which the chip sends even when it has no
//! data: byte 0 is the modem status and byte 1 the line status (AN232B-05, "Data Format"). A
//! caller strips them with [`Status::parse`](crate::vendor_serial::ftdi::Status::parse) and passes the rest on.
//!
//! - [`find`](crate::vendor_serial::ftdi::find) matches the interface and the chip.
//! - [`Serial::set_baud_rate`](crate::vendor_serial::ftdi::Serial::set_baud_rate), [`Serial::set_line_settings`](crate::vendor_serial::ftdi::Serial::set_line_settings), [`Serial::set_flow_control`](crate::vendor_serial::ftdi::Serial::set_flow_control),
//!   [`Serial::set_control_lines`](crate::vendor_serial::ftdi::Serial::set_control_lines) and [`Serial::reset`](crate::vendor_serial::ftdi::Serial::reset) build the five requests, and
//!   [`Serial::set_line_settings`](crate::vendor_serial::ftdi::Serial::set_line_settings) carries a break.
//! - [`Status::parse`](crate::vendor_serial::ftdi::Status::parse) reads the two status bytes and reports the lines.
//!
//! Each request names its port in `wIndex`: 0 on the single-port FT232B and FT232R, and 1 plus
//! the interface number on every other part ([`Serial::port`](crate::vendor_serial::ftdi::Serial::port)). The baud request's divisor bits
//! above 15 go to `wIndex` bit 0 on port 0 and to bit 8 beside the port otherwise. This is how
//! FreeBSD's `uftdi` (`uftdi_devtype_setup`, `uftdi_encode_baudrate`) and Linux's `ftdi_sio`
//! (`change_speed`) build them. The divisor arithmetic is AN232B-05's, written from the
//! arithmetic and the published table and copying no driver text. The FT8U232AM of
//! release 0x0200 and older takes a different divisor encoding and is refused. The FT245 parallel
//! first in, first out (FIFO) input shares the FT232's product id and interface shape, so `find`
//! accepts one, and the requests it builds are the UART's rather than the FIFO's.

use crate::descriptor::DescriptorError;
use crate::request::{Direction, Recipient, RequestKind, RequestType, SetupPacket};
use crate::vendor_serial::{
    ControlLines, LineSettings, LineSettingsError, Parity, StopBits, find_serial_interface,
};

/// FTDI's vendor id.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const VENDOR_ID: u16 = 0x0403;
/// The product id of the FT232AM, FT232BM and FT232R, which are one id across three releases.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const FT232_PRODUCT_ID: u16 = 0x6001;
/// The product id of the FT2232C, FT2232D and FT2232H, which are one id across the two clocks.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const FT2232_PRODUCT_ID: u16 = 0x6010;
/// The product id of the FT4232H and FT4232HA.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const FT4232_PRODUCT_ID: u16 = 0x6011;
/// The product id of the FT232H.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const FT232H_PRODUCT_ID: u16 = 0x6014;
/// The product id of the FT230X and FT231X, the FT-X series.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const FTX_PRODUCT_ID: u16 = 0x6015;

/// The vendor request `FTDI_SIO_RESET` (`0x00`), which resets the channel.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "FTDI_SIO_RESET")]
pub const RESET: u8 = 0x00;
/// The vendor request `FTDI_SIO_MODEM_CTRL` (`0x01`), which sets the data terminal ready (DTR) and
/// request to send (RTS) lines.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "FTDI_SIO_MODEM_CTRL")]
pub const MODEM_CONTROL: u8 = 0x01;
/// The vendor request `FTDI_SIO_SET_FLOW_CTRL` (`0x02`).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "FTDI_SIO_SET_FLOW_CTRL")]
pub const SET_FLOW_CONTROL: u8 = 0x02;
/// The vendor request `FTDI_SIO_SET_BAUD_RATE` (`0x03`), which carries the divisor in `wValue` and
/// the divisor's high bits and the port in `wIndex`.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "FTDI_SIO_SET_BAUD_RATE")]
pub const SET_BAUD_RATE: u8 = 0x03;
/// The vendor request `FTDI_SIO_SET_DATA` (`0x04`), which carries the data bits, parity and stop
/// bits in `wValue`.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "FTDI_SIO_SET_DATA")]
pub const SET_DATA: u8 = 0x04;
/// The vendor request `FTDI_SIO_GET_STATUS` (`0x05`), which answers the modem and line status.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "FTDI_SIO_GET_STATUS")]
pub const GET_MODEM_STATUS: u8 = 0x05;

/// The `wValue` bit `FTDI_SIO_SET_DATA_BREAK` (`0x4000`): the channel sends a break.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "FTDI_SIO_SET_DATA_BREAK")]
pub const BREAK_MASK: u16 = 0x4000;
/// The `wValue` mask of the modem control register's DTR bit.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const DATA_TERMINAL_READY_MASK: u16 = 0x0001;
/// The `wValue` mask of the modem control register's RTS bit.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const REQUEST_TO_SEND_MASK: u16 = 0x0002;
/// The `wValue` mask that tells the chip the DTR bit is meaningful, bit 8 of the modem control
/// register.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const DATA_TERMINAL_READY_CONTROL_MASK: u16 = 0x0100;
/// The `wValue` mask that tells the chip the RTS bit is meaningful, bit 9 of the modem control
/// register.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const REQUEST_TO_SEND_CONTROL_MASK: u16 = 0x0200;

/// How many bytes every bulk `IN` transfer starts with: the modem status and the line status.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const STATUS_BYTES: usize = 2;

/// The modem status bit `FTDI_RS0_CTS`: clear to send.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "FTDI_RS0_CTS")]
pub const CLEAR_TO_SEND_MASK: u8 = 0x10;
/// The modem status bit `FTDI_RS0_DSR`: data set ready.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "FTDI_RS0_DSR")]
pub const DATA_SET_READY_MASK: u8 = 0x20;
/// The modem status bit `FTDI_RS0_RI`: ring indicator.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "FTDI_RS0_RI")]
pub const RING_INDICATOR_MASK: u8 = 0x40;
/// The modem status bit `FTDI_RS0_RLSD`: receive line signal detect, also called carrier detect.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "FTDI_RS0_RLSD")]
pub const CARRIER_DETECT_MASK: u8 = 0x80;
/// The line status bit `FTDI_RS_DR`: data ready.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "FTDI_RS_DR")]
pub const DATA_READY_MASK: u8 = 0x01;
/// The line status bit `FTDI_RS_OE`: overrun error.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "FTDI_RS_OE")]
pub const OVERRUN_ERROR_MASK: u8 = 0x02;
/// The line status bit `FTDI_RS_PE`: parity error.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "FTDI_RS_PE")]
pub const PARITY_ERROR_MASK: u8 = 0x04;
/// The line status bit `FTDI_RS_FE`: framing error.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "FTDI_RS_FE")]
pub const FRAMING_ERROR_MASK: u8 = 0x08;
/// The line status bit `FTDI_RS_BI`: break interrupt.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "FTDI_RS_BI")]
pub const BREAK_INTERRUPT_MASK: u8 = 0x10;
/// The line status bits an error sets: overrun, parity, framing and the receiver queue's error.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const LINE_ERROR_MASK: u8 = 0x8e;

/// The `wIndex` byte that selects the request to send and clear to send (RTS/CTS) handshake in a
/// flow control request, `FTDI_SIO_RTS_CTS_HS`.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "FTDI_SIO_RTS_CTS_HS", alias = "RTS_CTS")]
pub const REQUEST_TO_SEND_CLEAR_TO_SEND_HANDSHAKE: u16 = 0x0100;
/// The `wIndex` byte that selects the data terminal ready and data set ready (DTR/DSR) handshake,
/// `FTDI_SIO_DTR_DSR_HS`.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "FTDI_SIO_DTR_DSR_HS", alias = "DTR_DSR")]
pub const DATA_TERMINAL_READY_DATA_SET_READY_HANDSHAKE: u16 = 0x0200;
/// The `wIndex` byte that selects the transmitter on (XON) and transmitter off (XOFF) handshake,
/// `FTDI_SIO_XON_XOFF_HS`: software flow control.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(
    alias = "FTDI_SIO_XON_XOFF_HS",
    alias = "software flow control",
    alias = "XON/XOFF"
)]
pub const SOFTWARE_FLOW_CONTROL_HANDSHAKE: u16 = 0x0400;

/// **Which of FTDI's two baud generators a chip has**, from its device release.
///
/// The product id does not name the clock: the FT2232C and the FT2232H share `0x6010`, and so do
/// the FT2232D and FT2232H. The release in `bcdDevice` does, and [`Chip::of_release`] reads it.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Chip {
    /// The 48 MHz parts: FT232B, FT2232C, FT2232D, FT232R and the FT-X series. The divisor base is
    /// 3,000,000, which is 48 MHz divided by 16.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Ft232,
    /// The 120 MHz parts: FT232H, FT2232H, FT4232H and the H variants. The divisor base is
    /// 12,000,000, which is 120 MHz divided by 10.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Ft232H,
}

impl Chip {
    /// The chip a `bcdDevice` value names, or `None` for a release whose arithmetic this module
    /// does not know: the FT8U232AM and older, which encode the divisor's fraction differently, and
    /// any value FTDI has not published.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::vendor_serial::ftdi::Chip;
    ///
    /// assert_eq!(Chip::of_release(0x0600), Some(Chip::Ft232));
    /// assert_eq!(Chip::of_release(0x0900), Some(Chip::Ft232H));
    /// assert_eq!(Chip::of_release(0x0200), None);
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn of_release(device_release_binary_coded_decimal: u16) -> Option<Chip> {
        match device_release_binary_coded_decimal {
            0x0400 | 0x0500 | 0x0600 | 0x1000 => Some(Chip::Ft232),
            0x0700 | 0x0800 | 0x0900 | 0x2800 | 0x2900 | 0x3000 | 0x3100 | 0x3200 | 0x3300
            | 0x3600 => Some(Chip::Ft232H),
            _ => None,
        }
    }

    /// The highest rate this generator reaches, in bits per second.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn maximum_bits_per_second(self) -> u32 {
        match self {
            Chip::Ft232 => 3_000_000,
            Chip::Ft232H => 12_000_000,
        }
    }
}

/// Whether `vendor_id` and `product_id` name an FTDI serial part this module drives.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[must_use]
pub const fn is_serial_adapter(vendor_id: u16, product_id: u16) -> bool {
    vendor_id == VENDOR_ID
        && matches!(
            product_id,
            FT232_PRODUCT_ID
                | FT2232_PRODUCT_ID
                | FT4232_PRODUCT_ID
                | FT232H_PRODUCT_ID
                | FTX_PRODUCT_ID
        )
}

/// **Why an FTDI serial adapter was not found, or a request was not built.** Each names the fact a
/// person at the bench needs.
///
/// A later release may add a refusal, or a field to one, so a `match` on it ends in a wildcard
/// arm and a pattern on a variant's fields ends in `..`.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum FtdiError {
    /// The configuration itself was refused, before the interface was found.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Descriptor(DescriptorError),
    /// The vendor and product id are not one of the serial parts in this module.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    NotFtdi,
    /// The device release names no baud generator this module knows.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    UnsupportedDeviceRelease {
        /// The release as `bcdDevice` carried it.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        device_release_binary_coded_decimal: u16,
    },
    /// The configuration has no vendor-specific interface with a bulk `IN` and a bulk `OUT`
    /// endpoint.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    NoSerialInterface,
    /// The rate is outside the range the chip's generator reaches, so no divisor exists.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    NoBaudRate {
        /// The rate asked for.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        bits_per_second: u32,
    },
    /// The line settings are not ones the vendor families define.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    LineSettings(LineSettingsError),
}

impl From<DescriptorError> for FtdiError {
    /// The configuration's own refusal, as [`FtdiError::Descriptor`].
    fn from(refusal: DescriptorError) -> FtdiError {
        FtdiError::Descriptor(refusal)
    }
}

impl From<LineSettingsError> for FtdiError {
    /// The line setting's own refusal, as [`FtdiError::LineSettings`].
    fn from(refusal: LineSettingsError) -> FtdiError {
        FtdiError::LineSettings(refusal)
    }
}

/// One line in lower case with no closing period, naming the field a variant carries. A refused
/// configuration prints as its [`DescriptorError`] does.
impl core::fmt::Display for FtdiError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Descriptor(refusal) => refusal.fmt(f),
            Self::NotFtdi => f.write_str("not an FTDI serial adapter"),
            Self::UnsupportedDeviceRelease {
                device_release_binary_coded_decimal,
            } => write!(
                f,
                "unsupported FTDI device release 0x{device_release_binary_coded_decimal:04x}"
            ),
            Self::NoSerialInterface => {
                f.write_str("no vendor interface with a bulk in and a bulk out endpoint")
            }
            Self::NoBaudRate { bits_per_second } => {
                write!(f, "no divisor for {bits_per_second} bits per second")
            }
            Self::LineSettings(refusal) => refusal.fmt(f),
        }
    }
}

impl core::error::Error for FtdiError {}

/// **An FTDI serial adapter: its interface, its bulk endpoints and its baud generator.** Only
/// [`find`] builds one, so every value describes an interface a device sent.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct Serial {
    configuration: u8,
    interface: u8,
    port: u8,
    bulk_in_endpoint: u8,
    bulk_in_maximum_packet_size_bytes: u16,
    bulk_out_endpoint: u8,
    bulk_out_maximum_packet_size_bytes: u16,
    chip: Chip,
}

impl Serial {
    /// The `bConfigurationValue` to select with `SET_CONFIGURATION`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn configuration_value(&self) -> u8 {
        self.configuration
    }

    /// The interface number, from which [`Serial::port`] follows.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn interface(&self) -> u8 {
        self.interface
    }

    /// **The port the vendor requests name in `wIndex`'s low byte**: 0 on the single-port FT232B
    /// and FT232R (releases 0x0400 and 0x0600), and 1 plus the interface number on every other
    /// part, whose first port FTDI numbers 1 (FreeBSD's `FTDI_PIT_SIOA`).
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn port(&self) -> u8 {
        self.port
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

    /// The chip's baud generator.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn chip(&self) -> Chip {
        self.chip
    }

    /// The divisor for `bits_per_second`, packed as the chip takes it, or the refusal of a rate
    /// this generator does not reach.
    ///
    /// # Errors
    ///
    /// [`FtdiError::NoBaudRate`] for a rate the generator does not reach, as [`divisor`] says.
    ///
    /// # Examples
    ///
    /// The table of AN232B-05, whose 9600 is `0x4138`:
    /// ```
    /// use universal_serial_bus_host::vendor_serial::ftdi::{Chip, divisor};
    ///
    /// assert_eq!(divisor(Chip::Ft232, 9600).unwrap().value(), 0x4138);
    /// assert_eq!(divisor(Chip::Ft232H, 12_000_000).unwrap().value(), 0x2_0000);
    /// assert!(divisor(Chip::Ft232, 0).is_err());
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn baud_divisor(&self, bits_per_second: u32) -> Result<BaudDivisor, FtdiError> {
        divisor(self.chip, bits_per_second)
    }

    /// **`FTDI_SIO_SET_BAUD_RATE`, on this adapter**: `wValue` holds the divisor's low word. On
    /// port 0, `wIndex` holds the divisor's [`BaudDivisor::high_bits`]; on any other port, it holds
    /// them in its high byte and the port in its low byte.
    ///
    /// # Errors
    ///
    /// [`FtdiError::NoBaudRate`] for a rate the generator does not reach.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::vendor_serial::ftdi::find;
    ///
    /// let configuration = [
    ///     9, 2, 32, 0, 1, 1, 0, 0x80, 50, // configuration 1, 32 bytes
    ///     9, 4, 0, 0, 2, 0xff, 0xff, 0xff, 0, // interface 0: vendor specific, two endpoints
    ///     7, 5, 0x81, 2, 64, 0, 0, // endpoint 1 `IN`, bulk
    ///     7, 5, 0x02, 2, 64, 0, 0, // endpoint 2 `OUT`, bulk
    /// ];
    /// let serial = find(0x0403, 0x6001, 0x0600, &configuration).unwrap();
    /// assert_eq!(serial.set_baud_rate(9600).unwrap().to_le_bytes(), [0x40, 0x03, 0x38, 0x41, 0, 0, 0, 0]);
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn set_baud_rate(&self, bits_per_second: u32) -> Result<SetupPacket, FtdiError> {
        let divisor = self.baud_divisor(bits_per_second)?;
        Ok(SetupPacket {
            request_type: vendor_request(),
            request: SET_BAUD_RATE,
            value: divisor.low_word(),
            index: if self.port == 0 {
                divisor.high_bits()
            } else {
                (divisor.high_bits() << 8) + u16::from(self.port)
            },
            length_bytes: 0,
        })
    }

    /// **`FTDI_SIO_SET_DATA`, on this adapter**: the data bits, parity and stop bits in `wValue`,
    /// and a break when `break_on` is set (AN232B-05).
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn set_line_settings(&self, settings: &LineSettings, break_on: bool) -> SetupPacket {
        let mut value = data_value(settings);
        if break_on {
            value |= BREAK_MASK;
        }
        SetupPacket {
            request_type: vendor_request(),
            request: SET_DATA,
            value,
            index: u16::from(self.port),
            length_bytes: 0,
        }
    }

    /// **`FTDI_SIO_SET_FLOW_CTRL`, on this adapter**: `wIndex` names the handshake in its high
    /// byte and the port in its low byte, and `wValue` carries the XON and XOFF characters for
    /// an XON/XOFF handshake.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn set_flow_control(&self, flow_control: FlowControl) -> SetupPacket {
        let (value, handshake) = match flow_control {
            FlowControl::None => (0, 0),
            FlowControl::RequestToSendClearToSend => (0, REQUEST_TO_SEND_CLEAR_TO_SEND_HANDSHAKE),
            FlowControl::DataTerminalReadyDataSetReady => {
                (0, DATA_TERMINAL_READY_DATA_SET_READY_HANDSHAKE)
            }
            FlowControl::XonXoff { xon, xoff } => (
                u16::from(xon) + (u16::from(xoff) << 8),
                SOFTWARE_FLOW_CONTROL_HANDSHAKE,
            ),
        };
        SetupPacket {
            request_type: vendor_request(),
            request: SET_FLOW_CONTROL,
            value,
            index: handshake + u16::from(self.port),
            length_bytes: 0,
        }
    }

    /// **`FTDI_SIO_MODEM_CTRL`, on this adapter**: raises or lowers the data terminal ready (DTR)
    /// and request to send (RTS) lines. Both line bits and both control bits are set, so the chip
    /// takes the request as a complete statement of the two lines.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn set_control_lines(&self, lines: ControlLines) -> SetupPacket {
        // The fields do not overlap, so sums are the same as bitwise ors and the arithmetic
        // mutants are detectable.
        let value = DATA_TERMINAL_READY_CONTROL_MASK
            + REQUEST_TO_SEND_CONTROL_MASK
            + if lines.data_terminal_ready {
                DATA_TERMINAL_READY_MASK
            } else {
                0
            }
            + if lines.request_to_send {
                REQUEST_TO_SEND_MASK
            } else {
                0
            };
        SetupPacket {
            request_type: vendor_request(),
            request: MODEM_CONTROL,
            value,
            index: u16::from(self.port),
            length_bytes: 0,
        }
    }

    /// **`FTDI_SIO_RESET`, on this adapter**: the value 0 resets the port's input and output,
    /// flow control and the two control lines.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn reset(&self) -> SetupPacket {
        SetupPacket {
            request_type: vendor_request(),
            request: RESET,
            value: 0,
            index: u16::from(self.port),
            length_bytes: 0,
        }
    }

    /// **`FTDI_SIO_GET_STATUS`, on this adapter**: the chip answers two bytes, which
    /// [`Status::parse`] reads.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn get_modem_status(&self) -> SetupPacket {
        SetupPacket {
            request_type: RequestType::new(
                Direction::DeviceToHost,
                RequestKind::Vendor,
                Recipient::Device,
            ),
            request: GET_MODEM_STATUS,
            value: 0,
            index: u16::from(self.port),
            length_bytes: STATUS_BYTES as u16,
        }
    }
}

/// A vendor request to the chip itself, which every FTDI request is.
const fn vendor_request() -> RequestType {
    RequestType::new(
        Direction::HostToDevice,
        RequestKind::Vendor,
        Recipient::Device,
    )
}

/// **The divisor a chip's baud generator takes**, in the packed form its request carries.
///
/// The value holds the 14-bit integer part and the fractional part in the chip's own encoding:
/// AN232B-05 calls the fractional part a sub-integer prescaler. Its code takes bits 16:14, and the
/// 120 MHz generator adds bit 17, so a packed value needs 18 bits. The request puts bits 15:0 in
/// `wValue` and the two above in `wIndex`, where [`Serial::set_baud_rate`] places them.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BaudDivisor(u32);

impl BaudDivisor {
    /// The packed value, as the two request words carry it.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn value(self) -> u32 {
        self.0
    }

    /// The low 16 bits, which `wValue` carries.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn low_word(self) -> u16 {
        self.0 as u16
    }

    /// Bits 17:16, moved down to bits 1:0. [`Serial::set_baud_rate`] puts them in `wIndex`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn high_bits(self) -> u16 {
        (self.0 >> 16) as u16
    }
}

/// **The divisor for `bits_per_second` on `chip`**, or [`FtdiError::NoBaudRate`] for a rate the
/// generator does not reach.
///
/// The 48 MHz generator divides 3,000,000 by the rate, in eighths, and packs the three bits into
/// the chip's sub-integer prescaler. The 120 MHz generator divides 12,000,000 and adds bit 17 to
/// turn off the divide by 2.5 that would otherwise halve the rate (AN232B-05). A rate below 1200 on
/// the 120 MHz parts uses the 48 MHz arithmetic, as FreeBSD and Linux do.
///
/// # Errors
///
/// [`FtdiError::NoBaudRate`] for 0, for a rate above [`Chip::maximum_bits_per_second`], and for a
/// rate below 184 bits per second, whose integer part would not fit the divisor's 14 bits
/// (FreeBSD's `uftdi_encode_baudrate` refuses only below 183, and packs 183 into the fraction).
///
/// # Examples
///
/// ```
/// use universal_serial_bus_host::vendor_serial::ftdi::{Chip, divisor};
///
/// let low_speed = divisor(Chip::Ft232, 115_200).unwrap();
/// assert_eq!((low_speed.low_word(), low_speed.high_bits()), (0x001a, 0));
/// assert!(divisor(Chip::Ft232, 183).is_err());
/// let high_speed = divisor(Chip::Ft232H, 115_200).unwrap();
/// assert_eq!(high_speed.value(), 0x2_c068);
/// ```
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub fn divisor(chip: Chip, bits_per_second: u32) -> Result<BaudDivisor, FtdiError> {
    if bits_per_second == 0 || bits_per_second > chip.maximum_bits_per_second() {
        return Err(FtdiError::NoBaudRate { bits_per_second });
    }
    let speed = u64::from(bits_per_second);
    let (divisor_eighths, high_speed) = match chip {
        Chip::Ft232H if bits_per_second >= 1200 => ((960_000_000 + 5 * speed) / (10 * speed), true),
        Chip::Ft232 | Chip::Ft232H => ((48_000_000 + speed) / (2 * speed), false),
    };
    if !integer_fits(divisor_eighths) {
        return Err(FtdiError::NoBaudRate { bits_per_second });
    }
    Ok(BaudDivisor(pack(divisor_eighths, high_speed)))
}

/// The largest integer part the divisor's 14 bits hold.
const MAXIMUM_DIVISOR_INTEGER: u64 = 0x3fff;

/// **Whether the integer part of `divisor_eighths` fits the divisor's 14 bits.** No whole rate
/// lands on the boundary itself (183 bits per second needs 16,393, 184 needs 16,304), so the
/// comparison is its own function and its test holds the boundary.
const fn integer_fits(divisor_eighths: u64) -> bool {
    divisor_eighths >> 3 <= MAXIMUM_DIVISOR_INTEGER
}

/// **The port for `interface` on the part `device_release_binary_coded_decimal` names**, or `None`
/// for interface 255 on a multi-port part, whose port would not fit a byte.
const fn port_of(device_release_binary_coded_decimal: u16, interface: u8) -> Option<u8> {
    match device_release_binary_coded_decimal {
        0x0400 | 0x0600 => Some(0),
        _ => interface.checked_add(1),
    }
}

/// Pack the divisor's eighths, `divisor_eighths`, into the chip's encoding, with bit 17 set for
/// the 120 MHz generator.
fn pack(divisor_eighths: u64, high_speed: bool) -> u32 {
    // AN232B-05's sub-integer prescaler: the code for each of the eight fractions, whose three
    // bits are not in order because the chip's own register is not the arithmetic.
    const FRACTIONS: [u32; 8] = [0, 3, 2, 4, 1, 5, 6, 7];
    // The integer and the fraction do not overlap, so a sum is the same as a bitwise or and the
    // arithmetic mutants are detectable.
    let mut divisor =
        ((divisor_eighths >> 3) as u32) + (FRACTIONS[(divisor_eighths & 7) as usize] << 14);
    if divisor == 1 {
        divisor = 0;
    } else if divisor == 0x4001 {
        divisor = 1;
    }
    if high_speed {
        divisor |= 0x0002_0000;
    }
    divisor
}

/// The `wValue` of `SET_DATA` for `settings`, without a break: the data bits in bits 3:0, the
/// parity in bits 10:8 and the stop bits in bits 13:11 (AN232B-05).
fn data_value(settings: &LineSettings) -> u16 {
    let parity = match settings.parity() {
        Parity::None => 0,
        Parity::Odd => 1,
        Parity::Even => 2,
        Parity::Mark => 3,
        Parity::Space => 4,
    };
    let stop_bits = match settings.stop_bits() {
        StopBits::One => 0,
        StopBits::OneAndAHalf => 1,
        StopBits::Two => 2,
    };
    u16::from(settings.data_bits()) + (parity << 8) + (stop_bits << 11)
}

/// **The handshake a channel runs**, the `wIndex` high byte of `FTDI_SIO_SET_FLOW_CTRL`.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlowControl {
    /// No handshake.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    None,
    /// Request to send and clear to send, the `RTS/CTS` handshake.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "RtsCts")]
    RequestToSendClearToSend,
    /// Data terminal ready and data set ready, the `DTR/DSR` handshake.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "DtrDsr")]
    DataTerminalReadyDataSetReady,
    /// The transmitter on (XON) and transmitter off (XOFF) characters, which the request carries:
    /// software flow control.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    XonXoff {
        /// The character that resumes transmission.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        xon: u8,
        /// The character that pauses it.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        xoff: u8,
    },
}

/// **Why a bulk `IN` transfer is not an FTDI transfer**: it holds fewer than the two status bytes
/// every transfer starts with.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum StatusError {
    /// Fewer than [`STATUS_BYTES`] bytes.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    TooShort {
        /// How many bytes there were.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        received_length_bytes: usize,
    },
}

/// One line in lower case with no closing period, naming the length that broke the rule.
impl core::fmt::Display for StatusError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::TooShort {
                received_length_bytes,
            } => write!(
                f,
                "an FTDI transfer of {received_length_bytes} bytes, not the two status bytes at least"
            ),
        }
    }
}

impl core::error::Error for StatusError {}

/// **The two status bytes that open an FTDI bulk `IN` transfer**, and the data after them.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Status {
    modem_status: u8,
    line_status: u8,
}

impl Status {
    /// Read the status bytes at the front of `transfer`, and answer them with the data after them.
    ///
    /// # Errors
    ///
    /// [`StatusError::TooShort`] for a transfer of fewer than [`STATUS_BYTES`] bytes. A transfer of
    /// exactly two bytes is the chip's status-only packet and answers an empty slice.
    ///
    /// # Examples
    ///
    /// A packet that carries a byte after the status:
    /// ```
    /// use universal_serial_bus_host::vendor_serial::ftdi::Status;
    ///
    /// let (status, data) = Status::parse(&[0x30, 0x00, b'h', b'i']).unwrap();
    /// assert_eq!(data, b"hi");
    /// assert!(status.has_clear_to_send() && status.has_data_set_ready());
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn parse(transfer: &[u8]) -> Result<(Status, &[u8]), StatusError> {
        match *transfer {
            [modem_status, line_status, ref data @ ..] => Ok((
                Status {
                    modem_status,
                    line_status,
                },
                data,
            )),
            _ => Err(StatusError::TooShort {
                received_length_bytes: transfer.len(),
            }),
        }
    }

    /// The modem status byte, as the chip sent it.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn modem_status(&self) -> u8 {
        self.modem_status
    }

    /// The line status byte, as the chip sent it.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn line_status(&self) -> u8 {
        self.line_status
    }

    /// Whether clear to send was asserted.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn has_clear_to_send(&self) -> bool {
        self.modem_status & CLEAR_TO_SEND_MASK != 0
    }

    /// Whether data set ready was asserted.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn has_data_set_ready(&self) -> bool {
        self.modem_status & DATA_SET_READY_MASK != 0
    }

    /// Whether the ring indicator was asserted.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn has_ring_indicator(&self) -> bool {
        self.modem_status & RING_INDICATOR_MASK != 0
    }

    /// Whether the carrier was detected.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn has_carrier_detect(&self) -> bool {
        self.modem_status & CARRIER_DETECT_MASK != 0
    }

    /// Whether the receiver holds a byte.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn has_data_ready(&self) -> bool {
        self.line_status & DATA_READY_MASK != 0
    }

    /// Whether the receiver overran.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn has_overrun_error(&self) -> bool {
        self.line_status & OVERRUN_ERROR_MASK != 0
    }

    /// Whether the receiver saw a parity error.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn has_parity_error(&self) -> bool {
        self.line_status & PARITY_ERROR_MASK != 0
    }

    /// Whether the receiver saw a framing error.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn has_framing_error(&self) -> bool {
        self.line_status & FRAMING_ERROR_MASK != 0
    }

    /// Whether the receiver saw a break.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn has_break(&self) -> bool {
        self.line_status & BREAK_INTERRUPT_MASK != 0
    }

    /// Whether any line error was set: an overrun, a parity error, a framing error or the
    /// receiver queue's error.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn has_line_error(&self) -> bool {
        self.line_status & LINE_ERROR_MASK != 0
    }
}

/// **Find an FTDI serial interface in a configuration**, and the chip's baud generator.
///
/// # Errors
///
/// [`FtdiError::NotFtdi`] for a vendor and product id this module does not drive,
/// [`FtdiError::UnsupportedDeviceRelease`] for a release whose divisor encoding it does not know,
/// [`FtdiError::Descriptor`] for what the walk refuses, and [`FtdiError::NoSerialInterface`] when
/// no vendor interface holds a bulk pair, or the one that does is interface 255 on a multi-port
/// part, whose port would not fit `wIndex`'s low byte.
///
/// # Examples
///
/// ```
/// use universal_serial_bus_host::vendor_serial::ftdi::{Chip, find};
///
/// let configuration = [
///     9, 2, 32, 0, 1, 1, 0, 0x80, 50, // configuration 1, 32 bytes
///     9, 4, 0, 0, 2, 0xff, 0xff, 0xff, 0, // interface 0: vendor specific, two endpoints
///     7, 5, 0x81, 2, 64, 0, 0, // endpoint 1 `IN`, bulk
///     7, 5, 0x02, 2, 64, 0, 0, // endpoint 2 `OUT`, bulk
/// ];
/// let serial = find(0x0403, 0x6001, 0x0600, &configuration).unwrap();
/// assert_eq!((serial.interface(), serial.port(), serial.chip()), (0, 0, Chip::Ft232));
/// assert_eq!((serial.bulk_in_endpoint(), serial.bulk_out_endpoint()), (0x81, 0x02));
/// ```
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub fn find(
    vendor_id: u16,
    product_id: u16,
    device_release_binary_coded_decimal: u16,
    configuration: &[u8],
) -> Result<Serial, FtdiError> {
    if !is_serial_adapter(vendor_id, product_id) {
        return Err(FtdiError::NotFtdi);
    }
    let Some(chip) = Chip::of_release(device_release_binary_coded_decimal) else {
        return Err(FtdiError::UnsupportedDeviceRelease {
            device_release_binary_coded_decimal,
        });
    };
    let Some(found) = find_serial_interface(configuration)? else {
        return Err(FtdiError::NoSerialInterface);
    };
    let Some(port) = port_of(device_release_binary_coded_decimal, found.interface()) else {
        return Err(FtdiError::NoSerialInterface);
    };
    Ok(Serial {
        configuration: found.configuration(),
        interface: found.interface(),
        port,
        bulk_in_endpoint: found.bulk_in_endpoint(),
        bulk_in_maximum_packet_size_bytes: found.bulk_in_maximum_packet_size_bytes(),
        bulk_out_endpoint: found.bulk_out_endpoint(),
        bulk_out_maximum_packet_size_bytes: found.bulk_out_maximum_packet_size_bytes(),
        chip,
    })
}

#[cfg(test)]
mod tests {
    extern crate std;
    use std::string::ToString;

    use super::*;

    /// An FTDI interface as the FT232R reports it: vendor class, one bulk pair.
    const SERIAL: [u8; 32] = [
        9, 2, 32, 0, 1, 1, 0, 0x80, 50, //
        9, 4, 0, 0, 2, 0xff, 0xff, 0xff, 0, //
        7, 5, 0x81, 2, 64, 0, 0, //
        7, 5, 0x02, 2, 64, 0, 0,
    ];

    /// AN232B-05's table for the 48 MHz generator.
    const PUBLISHED: [(u32, u32); 13] = [
        (300, 0x2710),
        (600, 0x1388),
        (1200, 0x09c4),
        (2400, 0x04e2),
        (4800, 0x0271),
        (9600, 0x4138),
        (19_200, 0x809c),
        (38_400, 0xc04e),
        (57_600, 0xc034),
        (115_200, 0x001a),
        (230_400, 0x000d),
        (460_800, 0x4006),
        (921_600, 0x8003),
    ];

    #[test]
    fn the_finder_answers_the_interface_and_the_chip() {
        let serial = find(0x0403, 0x6001, 0x0600, &SERIAL).unwrap();
        assert_eq!(serial.configuration_value(), 1);
        assert_eq!(serial.interface(), 0);
        assert_eq!(serial.port(), 0);
        assert_eq!(serial.bulk_in_endpoint(), 0x81);
        assert_eq!(serial.bulk_in_maximum_packet_size_bytes(), 64);
        assert_eq!(serial.bulk_out_endpoint(), 0x02);
        assert_eq!(serial.bulk_out_maximum_packet_size_bytes(), 64);
        assert_eq!(serial.chip(), Chip::Ft232);
        let high_speed = find(0x0403, 0x6014, 0x0900, &SERIAL).unwrap();
        assert_eq!(high_speed.chip(), Chip::Ft232H);
        let mut configuration = SERIAL;
        configuration[5] = 2;
        let changed = find(0x0403, 0x6001, 0x0600, &configuration).unwrap();
        assert_eq!(changed.configuration_value(), 2);
    }

    #[test]
    fn the_finder_refuses_another_vendor_a_release_it_does_not_know_and_no_pair() {
        assert_eq!(
            find(0x10c4, 0xea60, 0x0600, &SERIAL),
            Err(FtdiError::NotFtdi)
        );
        assert_eq!(
            find(0x0403, 0x6001, 0x0200, &SERIAL),
            Err(FtdiError::UnsupportedDeviceRelease {
                device_release_binary_coded_decimal: 0x0200
            })
        );
        let mut configuration = SERIAL;
        configuration[14] = 0x03;
        assert_eq!(
            find(0x0403, 0x6001, 0x0600, &configuration),
            Err(FtdiError::NoSerialInterface)
        );
        // A vendor interface with an interrupt endpoint and no bulk pair is not one.
        let mut configuration = SERIAL;
        configuration[19] = 3;
        configuration[26] = 3;
        assert_eq!(
            find(0x0403, 0x6001, 0x0600, &configuration),
            Err(FtdiError::NoSerialInterface)
        );
    }

    #[test]
    fn the_later_channel_completes_a_pair_the_first_lacks() {
        // Interface 0 with a bulk `IN` only, then interface 1 with both.
        let configuration = [
            9, 2, 48, 0, 2, 1, 0, 0x80, 50, //
            9, 4, 0, 0, 1, 0xff, 0xff, 0xff, 0, //
            7, 5, 0x81, 2, 64, 0, 0, //
            9, 4, 1, 0, 2, 0xff, 0xff, 0xff, 0, //
            7, 5, 0x82, 2, 64, 0, 0, //
            7, 5, 0x03, 2, 64, 0, 0, //
        ];
        let serial = find(0x0403, 0x6010, 0x0700, &configuration).unwrap();
        assert_eq!(
            (serial.interface(), serial.port(), serial.chip()),
            (1, 2, Chip::Ft232H)
        );
        assert_eq!(
            (serial.bulk_in_endpoint(), serial.bulk_out_endpoint()),
            (0x82, 0x03)
        );
    }

    #[test]
    fn the_divisor_matches_an232b_zero_five_s_table() {
        for (bits_per_second, expected) in PUBLISHED {
            assert_eq!(
                divisor(Chip::Ft232, bits_per_second).unwrap().value(),
                expected,
                "{bits_per_second}"
            );
        }
        // The 120 MHz table, whose entries carry bit 17.
        for (bits_per_second, expected) in [
            (9600, 0x2_04e2),
            (115_200, 0x2_c068),
            (460_800, 0x2_001a),
            (921_600, 0x2_000d),
            (1202, 0x3_26ff),
            (9601, 0x3_c4e1),
            (3_000_000, 0x2_0004),
            (12_000_000, 0x2_0000),
        ] {
            assert_eq!(
                divisor(Chip::Ft232H, bits_per_second).unwrap().value(),
                expected,
                "{bits_per_second}"
            );
        }
        // Below 1200 the high-speed parts take the 48 MHz divisor, and 1200 itself does not.
        assert_eq!(divisor(Chip::Ft232H, 300).unwrap().value(), 0x2710);
        assert_eq!(divisor(Chip::Ft232H, 1200).unwrap().value(), 0x2_2710);
    }

    #[test]
    fn every_published_product_id_is_an_ftdi_adapter() {
        for product_id in [
            FT232_PRODUCT_ID,
            FT2232_PRODUCT_ID,
            FT4232_PRODUCT_ID,
            FT232H_PRODUCT_ID,
            FTX_PRODUCT_ID,
        ] {
            assert!(
                is_serial_adapter(VENDOR_ID, product_id),
                "{product_id:#06x}"
            );
            assert_eq!(
                crate::vendor_serial::Family::of(VENDOR_ID, product_id),
                Some(crate::vendor_serial::Family::Ftdi)
            );
        }
        assert!(!is_serial_adapter(VENDOR_ID, 0x6000));
        assert!(!is_serial_adapter(0x10c4, FT232_PRODUCT_ID));
    }

    #[test]
    fn the_chip_names_each_release_it_drives() {
        for (release, chip) in [
            (0x0400u16, Chip::Ft232),
            (0x0500, Chip::Ft232),
            (0x0600, Chip::Ft232),
            (0x1000, Chip::Ft232),
            (0x0700, Chip::Ft232H),
            (0x0800, Chip::Ft232H),
            (0x0900, Chip::Ft232H),
            (0x2800, Chip::Ft232H),
            (0x2900, Chip::Ft232H),
            (0x3000, Chip::Ft232H),
            (0x3100, Chip::Ft232H),
            (0x3200, Chip::Ft232H),
            (0x3300, Chip::Ft232H),
            (0x3600, Chip::Ft232H),
        ] {
            assert_eq!(Chip::of_release(release), Some(chip), "{release:#06x}");
        }
        for release in [0x0000, 0x0100, 0x0200, 0x0300, 0x0a00, 0xffff] {
            assert_eq!(Chip::of_release(release), None, "{release:#06x}");
        }
    }

    #[test]
    fn the_divisor_refuses_a_rate_the_generator_does_not_reach() {
        for chip in [Chip::Ft232, Chip::Ft232H] {
            assert_eq!(
                divisor(chip, 0),
                Err(FtdiError::NoBaudRate { bits_per_second: 0 })
            );
            let above = chip.maximum_bits_per_second() + 1;
            assert_eq!(
                divisor(chip, above),
                Err(FtdiError::NoBaudRate {
                    bits_per_second: above
                })
            );
        }
        assert!(divisor(Chip::Ft232, 3_000_000).is_ok());
        assert!(divisor(Chip::Ft232H, 12_000_000).is_ok());
        // Below 184 bits per second the integer part needs a fifteenth bit, which would land in
        // the fraction code: 183 would pack as `0x8009`, about 324,000 bits per second.
        for chip in [Chip::Ft232, Chip::Ft232H] {
            for bits_per_second in [1, 100, 183] {
                assert_eq!(
                    divisor(chip, bits_per_second),
                    Err(FtdiError::NoBaudRate { bits_per_second }),
                    "{chip:?} at {bits_per_second}"
                );
            }
            assert_eq!(divisor(chip, 184).unwrap().value() & 0x3fff, 16_304);
        }
    }

    #[test]
    fn the_largest_integer_part_fits_and_the_next_does_not() {
        assert!(integer_fits(0));
        assert!(integer_fits((MAXIMUM_DIVISOR_INTEGER << 3) | 7));
        assert!(!integer_fits((MAXIMUM_DIVISOR_INTEGER + 1) << 3));
    }

    #[test]
    fn the_port_is_zero_only_on_the_single_port_forty_eight_megahertz_parts() {
        for (product, release, port) in [
            (0x6001, 0x0400, 0),
            (0x6001, 0x0600, 0),
            (0x6010, 0x0500, 1),
            (0x6010, 0x0700, 1),
            (0x6011, 0x0800, 1),
            (0x6014, 0x0900, 1),
            (0x6015, 0x1000, 1),
        ] {
            assert_eq!(
                find(0x0403, product, release, &SERIAL).unwrap().port(),
                port,
                "{release:#06x}"
            );
        }
        // Interface 255 on a multi-port part has no port that fits the byte.
        let mut configuration = SERIAL;
        configuration[11] = 255;
        assert_eq!(
            find(0x0403, 0x6010, 0x0700, &configuration),
            Err(FtdiError::NoSerialInterface)
        );
        assert_eq!(
            find(0x0403, 0x6001, 0x0600, &configuration).map(|serial| serial.port()),
            Ok(0)
        );
    }

    #[test]
    fn the_baud_request_puts_bit_sixteen_where_the_part_reads_it() {
        // 14,400 is 208 and 3/8, whose fraction code 4 sets divisor bit 16.
        let single_port = find(0x0403, 0x6001, 0x0600, &SERIAL).unwrap();
        assert_eq!(
            single_port.set_baud_rate(14_400).unwrap().to_le_bytes(),
            [0x40, 0x03, 0xd0, 0x00, 0x01, 0x00, 0, 0]
        );
        let two_port = find(0x0403, 0x6010, 0x0500, &SERIAL).unwrap();
        assert_eq!(
            two_port.set_baud_rate(14_400).unwrap().to_le_bytes(),
            [0x40, 0x03, 0xd0, 0x00, 0x01, 0x01, 0, 0]
        );
    }

    #[test]
    fn the_divisor_is_split_where_the_baud_request_puts_it() {
        let divisor = divisor(Chip::Ft232H, 115_200).unwrap();
        assert_eq!(divisor.low_word(), 0xc068);
        assert_eq!(divisor.high_bits(), 0b10);
        // The FT232H's one interface is port 1, as Linux's `change_speed` sends it.
        let serial = find(0x0403, 0x6014, 0x0900, &SERIAL).unwrap();
        assert_eq!(
            serial.set_baud_rate(115_200).unwrap().to_le_bytes(),
            [0x40, 0x03, 0x68, 0xc0, 0x01, 0x02, 0, 0]
        );
    }

    #[test]
    fn the_line_settings_are_laid_out_as_an232b_zero_five_says() {
        let settings = LineSettings::new(8, Parity::None, StopBits::One).unwrap();
        assert_eq!(data_value(&settings), 0x0008);
        let settings = LineSettings::new(7, Parity::Even, StopBits::Two).unwrap();
        assert_eq!(data_value(&settings), 0x1207);
        let settings = LineSettings::new(5, Parity::Mark, StopBits::OneAndAHalf).unwrap();
        assert_eq!(data_value(&settings), 0x0b05);
        let settings = LineSettings::new(6, Parity::Odd, StopBits::One).unwrap();
        assert_eq!(data_value(&settings), 0x0106);
        let settings = LineSettings::new(8, Parity::Space, StopBits::One).unwrap();
        assert_eq!(data_value(&settings), 0x0408);
    }

    #[test]
    fn the_requests_are_laid_out_as_the_vendor_requests_are() {
        let serial = find(0x0403, 0x6001, 0x0600, &SERIAL).unwrap();
        let settings = LineSettings::new(8, Parity::None, StopBits::One).unwrap();
        assert_eq!(
            serial.set_line_settings(&settings, false).to_le_bytes(),
            [0x40, 0x04, 0x08, 0x00, 0, 0, 0, 0]
        );
        assert_eq!(
            serial.set_line_settings(&settings, true).to_le_bytes(),
            [0x40, 0x04, 0x08, 0x40, 0, 0, 0, 0]
        );
        assert_eq!(
            serial.set_flow_control(FlowControl::None).to_le_bytes(),
            [0x40, 0x02, 0, 0, 0, 0, 0, 0]
        );
        assert_eq!(
            serial
                .set_flow_control(FlowControl::RequestToSendClearToSend)
                .to_le_bytes(),
            [0x40, 0x02, 0, 0, 0, 1, 0, 0]
        );
        assert_eq!(
            serial
                .set_flow_control(FlowControl::DataTerminalReadyDataSetReady)
                .to_le_bytes(),
            [0x40, 0x02, 0, 0, 0, 2, 0, 0]
        );
        assert_eq!(
            serial
                .set_flow_control(FlowControl::XonXoff {
                    xon: 0x11,
                    xoff: 0x13
                })
                .to_le_bytes(),
            [0x40, 0x02, 0x11, 0x13, 0, 4, 0, 0]
        );
        assert_eq!(
            serial
                .set_control_lines(ControlLines {
                    data_terminal_ready: true,
                    request_to_send: false,
                })
                .to_le_bytes(),
            [0x40, 0x01, 0x01, 0x03, 0, 0, 0, 0]
        );
        assert_eq!(
            serial
                .set_control_lines(ControlLines {
                    data_terminal_ready: false,
                    request_to_send: true,
                })
                .to_le_bytes(),
            [0x40, 0x01, 0x02, 0x03, 0, 0, 0, 0]
        );
        assert_eq!(serial.reset().to_le_bytes(), [0x40, 0x00, 0, 0, 0, 0, 0, 0]);
        assert_eq!(
            serial.get_modem_status().to_le_bytes(),
            [0xc0, 0x05, 0, 0, 0, 0, 2, 0]
        );
        // Port 1, the first interface of a multi-port part, in every request.
        let serial = find(0x0403, 0x6010, 0x0700, &SERIAL).unwrap();
        assert_eq!(
            serial
                .set_flow_control(FlowControl::RequestToSendClearToSend)
                .to_le_bytes(),
            [0x40, 0x02, 0, 0, 1, 1, 0, 0]
        );
        assert_eq!(
            serial.set_line_settings(&settings, false).to_le_bytes(),
            [0x40, 0x04, 0x08, 0x00, 1, 0, 0, 0]
        );
        assert_eq!(
            serial
                .set_control_lines(ControlLines::default())
                .to_le_bytes(),
            [0x40, 0x01, 0x00, 0x03, 1, 0, 0, 0]
        );
        assert_eq!(serial.reset().to_le_bytes(), [0x40, 0x00, 0, 0, 1, 0, 0, 0]);
        assert_eq!(
            serial.get_modem_status().to_le_bytes(),
            [0xc0, 0x05, 0, 0, 1, 0, 2, 0]
        );
        // A port in the same request word as the divisor's high bits and the handshake.
        let at_four = Serial {
            configuration: 1,
            interface: 3,
            port: 4,
            bulk_in_endpoint: 0x81,
            bulk_in_maximum_packet_size_bytes: 64,
            bulk_out_endpoint: 0x02,
            bulk_out_maximum_packet_size_bytes: 64,
            chip: Chip::Ft232,
        };
        assert_eq!(
            at_four.set_baud_rate(14_400).unwrap().to_le_bytes(),
            [0x40, 0x03, 0xd0, 0x00, 0x04, 0x01, 0, 0]
        );
        assert_eq!(
            at_four
                .set_flow_control(FlowControl::RequestToSendClearToSend)
                .to_le_bytes(),
            [0x40, 0x02, 0, 0, 0x04, 0x01, 0, 0]
        );
    }

    #[test]
    fn the_status_reads_each_bit_and_strips_the_two_bytes() {
        let modem_readers: [fn(&Status) -> bool; 4] = [
            Status::has_clear_to_send,
            Status::has_data_set_ready,
            Status::has_ring_indicator,
            Status::has_carrier_detect,
        ];
        for (index, bit) in [0x10u8, 0x20, 0x40, 0x80].into_iter().enumerate() {
            let bytes = [bit, 0, 0xaa, 0xbb];
            let (status, data) = Status::parse(&bytes).unwrap();
            assert_eq!(data, [0xaa, 0xbb]);
            assert_eq!(status.modem_status(), bit);
            assert_eq!(status.line_status(), 0);
            for (other, read) in modem_readers.iter().enumerate() {
                assert_eq!(read(&status), other == index, "bit {bit}, reader {other}");
            }
        }
        let line_readers: [fn(&Status) -> bool; 5] = [
            Status::has_data_ready,
            Status::has_overrun_error,
            Status::has_parity_error,
            Status::has_framing_error,
            Status::has_break,
        ];
        for (index, bit) in [0x01u8, 0x02, 0x04, 0x08, 0x10].into_iter().enumerate() {
            let (status, _) = Status::parse(&[0, bit]).unwrap();
            assert_eq!(status.modem_status(), 0);
            assert_eq!(status.line_status(), bit);
            for (other, read) in line_readers.iter().enumerate() {
                assert_eq!(read(&status), other == index, "bit {bit}, reader {other}");
            }
        }
        // The line error is the overrun, parity and framing bits and the receiver queue's error,
        // not the break.
        for (bit, expected) in [
            (0x01, false),
            (0x02, true),
            (0x04, true),
            (0x08, true),
            (0x10, false),
            (0x80, true),
        ] {
            assert_eq!(
                Status::parse(&[0, bit]).unwrap().0.has_line_error(),
                expected,
                "bit {bit}"
            );
        }
        let (status, data) = Status::parse(&[0x30, 0x00]).unwrap();
        assert_eq!(data, []);
        assert!(status.has_clear_to_send() && status.has_data_set_ready());
        assert_eq!(
            Status::parse(&[0x30]),
            Err(StatusError::TooShort {
                received_length_bytes: 1
            })
        );
        assert_eq!(
            Status::parse(&[]),
            Err(StatusError::TooShort {
                received_length_bytes: 0
            })
        );
    }

    #[test]
    fn the_divisor_packs_the_fraction_it_rounds_to() {
        // 14400 keeps the eighth in bit 16: 208 and 3/8, where three eighths become the code 4.
        assert_eq!(divisor(Chip::Ft232, 14_400).unwrap().value(), 0x1_00d0);
        // 28800 is 208 and 2/8, whose code is 2.
        assert_eq!(divisor(Chip::Ft232, 28_800).unwrap().value(), 0xc068);
        // The special cases AN232B-05 names: 1.0 is 0 and 1.5 is 1.
        assert_eq!(divisor(Chip::Ft232, 3_000_000).unwrap().value(), 0);
        assert_eq!(divisor(Chip::Ft232, 2_000_000).unwrap().value(), 1);
    }

    #[test]
    fn the_refusals_print_one_line_each() {
        assert_eq!(FtdiError::NotFtdi.to_string(), "not an FTDI serial adapter");
        assert_eq!(
            FtdiError::UnsupportedDeviceRelease {
                device_release_binary_coded_decimal: 0x0200
            }
            .to_string(),
            "unsupported FTDI device release 0x0200"
        );
        assert_eq!(
            FtdiError::NoSerialInterface.to_string(),
            "no vendor interface with a bulk in and a bulk out endpoint"
        );
        assert_eq!(
            FtdiError::NoBaudRate { bits_per_second: 0 }.to_string(),
            "no divisor for 0 bits per second"
        );
        assert_eq!(
            StatusError::TooShort {
                received_length_bytes: 1
            }
            .to_string(),
            "an FTDI transfer of 1 bytes, not the two status bytes at least"
        );
        assert_eq!(
            LineSettingsError::UndefinedDataBits { data_bits: 9 }.to_string(),
            "undefined data bits 9"
        );
    }
}

#[cfg(kani)]
mod verification {
    use super::{
        Chip, LINE_ERROR_MASK, LineSettings, Parity, Serial, Status, StopBits, data_value, divisor,
        find,
    };

    /// Falsification: replayable `falsifications/vendor_serial.ftdi.verification.the_baud_divisor_is_total_and_matches_an232b_zero_five.patch`
    /// **The divisor is total and matches AN232B-05's table**: for every rate and either chip, the
    /// arithmetic never panics, refuses 0, above the generator and below 184 bits per second, and
    /// answers the published divisor for each rate in the table. Every packed divisor fits the
    /// request's 18 bits.
    #[kani::proof]
    fn the_baud_divisor_is_total_and_matches_an232b_zero_five() {
        let chip = if kani::any() {
            Chip::Ft232
        } else {
            Chip::Ft232H
        };
        let bits_per_second: u32 = kani::any();
        // Below 184 the integer part of the divisor needs more than its 14 bits.
        let reached = (184..=chip.maximum_bits_per_second()).contains(&bits_per_second);
        if let Ok(divisor) = divisor(chip, bits_per_second) {
            assert!(reached, "only a rate the generator reaches");
            assert!(divisor.value() >> 18 == 0, "no bit above the request's 18");
        } else {
            assert!(!reached, "every rate the generator reaches");
        }
        for (rate, expected) in [
            (300u32, 0x2710u32),
            (600, 0x1388),
            (1200, 0x09c4),
            (2400, 0x04e2),
            (4800, 0x0271),
            (9600, 0x4138),
            (19_200, 0x809c),
            (38_400, 0xc04e),
            (57_600, 0xc034),
            (115_200, 0x001a),
            (230_400, 0x000d),
            (460_800, 0x4006),
            (921_600, 0x8003),
        ] {
            assert!(
                divisor(Chip::Ft232, rate).unwrap().value() == expected,
                "the 48 MHz table"
            );
        }
        for (rate, expected) in [
            (9600u32, 0x2_04e2u32),
            (115_200, 0x2_c068),
            (460_800, 0x2_001a),
            (921_600, 0x2_000d),
            (1202, 0x3_26ff),
            (9601, 0x3_c4e1),
            (3_000_000, 0x2_0004),
            (12_000_000, 0x2_0000),
        ] {
            assert!(
                divisor(Chip::Ft232H, rate).unwrap().value() == expected,
                "the 120 MHz table"
            );
        }
        // Not vacuous: the arithmetic answers a divisor for the common rate.
        kani::cover!(divisor(Chip::Ft232, 9600).is_ok());
    }

    /// Falsification: replayable `falsifications/vendor_serial.ftdi.verification.the_line_settings_and_requests_are_laid_out_as_an232b_zero_five.patch`
    /// **The line settings and every request are laid out as AN232B-05 says**: for every settings
    /// value and both control lines, the data value keeps the data bits in bits 3:0, the parity in
    /// bits 10:8 and the stop bits in bits 13:11, and the break is bit 14. The baud request puts
    /// the divisor's low word in `wValue`. Its high bits go to `wIndex` bit 0 on port 0, and to bit
    /// 8 beside the port on any other. Every request names the port in `wIndex`'s low byte.
    #[kani::proof]
    fn the_line_settings_and_requests_are_laid_out_as_an232b_zero_five() {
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
        let value = data_value(&settings);
        let expected_parity = match parity {
            Parity::None => 0u16,
            Parity::Odd => 1,
            Parity::Even => 2,
            Parity::Mark => 3,
            Parity::Space => 4,
        };
        let expected_stop_bits = match stop_bits {
            StopBits::One => 0u16,
            StopBits::OneAndAHalf => 1,
            StopBits::Two => 2,
        };
        assert!(value & 0x000f == u16::from(data_bits), "the data bits");
        assert!(value >> 8 & 7 == expected_parity, "the parity");
        assert!(value >> 11 & 7 == expected_stop_bits, "the stop bits");
        assert!(value & 0x4000 == 0, "no break in the data value");
        assert!(value & 0x8000 == 0, "no reserved bit");
        let port: u8 = kani::any();
        let chip = if kani::any() {
            Chip::Ft232
        } else {
            Chip::Ft232H
        };
        let serial = Serial {
            configuration: 1,
            interface: 3,
            port,
            bulk_in_endpoint: 0x81,
            bulk_in_maximum_packet_size_bytes: 64,
            bulk_out_endpoint: 0x02,
            bulk_out_maximum_packet_size_bytes: 64,
            chip,
        };
        let packet = serial.set_line_settings(&settings, true);
        assert!(packet.value == value | 0x4000, "the break is bit 14");
        assert!(packet.index == u16::from(port) && packet.length_bytes == 0);
        // 14,400 sets divisor bit 16 on the 48 MHz generator, and 115,200 bit 17 on the 120 MHz.
        let rate = if chip == Chip::Ft232 { 14_400 } else { 115_200 };
        let baud = serial.set_baud_rate(rate).unwrap();
        let divisor = divisor(chip, rate).unwrap();
        assert!(divisor.high_bits() != 0);
        assert!(baud.value == divisor.low_word());
        if port == 0 {
            assert!(baud.index == divisor.high_bits(), "the high bits at bit 0");
        } else {
            assert!(
                baud.index == divisor.high_bits() << 8 | u16::from(port),
                "the high bits at bit 8, the port below"
            );
        }
        let lines = serial.set_control_lines(crate::vendor_serial::ControlLines {
            data_terminal_ready: kani::any(),
            request_to_send: kani::any(),
        });
        assert!(lines.value & 0x0300 == 0x0300, "both lines are controlled");
        assert!(lines.value & !0x0303 == 0, "only the line and control bits");
        assert!(lines.index == u16::from(port), "the port");
        assert!(serial.reset().value == 0 && serial.reset().index == u16::from(port));
        let status = serial.get_modem_status();
        assert!(status.length_bytes == 2 && status.index == u16::from(port));
        kani::cover!(data_value(&settings) == u16::from(data_bits));
    }

    /// Falsification: replayable `falsifications/vendor_serial.ftdi.verification.the_status_reader_is_total_and_reads_the_two_leading_bytes.patch`
    /// **The status reader is total and reads the two leading bytes**: for every transfer of up to
    /// eight bytes, `Status::parse` refuses only fewer than two bytes, answers the rest as data,
    /// and each line reads its own bit and no other. The line error covers overrun, parity,
    /// framing and the receiver queue's error.
    #[kani::proof]
    #[kani::unwind(10)]
    fn the_status_reader_is_total_and_reads_the_two_leading_bytes() {
        let bytes: [u8; 8] = kani::any();
        let len: usize = kani::any();
        kani::assume(len <= bytes.len());
        if let Ok((status, data)) = Status::parse(&bytes[..len]) {
            assert!(len >= 2, "the two status bytes");
            assert!(data.len() == len - 2, "the data after them");
            for (index, byte) in data.iter().enumerate() {
                assert!(*byte == bytes[index + 2], "the same bytes");
            }
            assert!(status.modem_status() == bytes[0]);
            assert!(status.line_status() == bytes[1]);
            assert!(status.has_clear_to_send() == (bytes[0] & 0x10 != 0));
            assert!(status.has_data_set_ready() == (bytes[0] & 0x20 != 0));
            assert!(status.has_ring_indicator() == (bytes[0] & 0x40 != 0));
            assert!(status.has_carrier_detect() == (bytes[0] & 0x80 != 0));
            assert!(status.has_data_ready() == (bytes[1] & 0x01 != 0));
            assert!(status.has_overrun_error() == (bytes[1] & 0x02 != 0));
            assert!(status.has_parity_error() == (bytes[1] & 0x04 != 0));
            assert!(status.has_framing_error() == (bytes[1] & 0x08 != 0));
            assert!(status.has_break() == (bytes[1] & 0x10 != 0));
            assert!(
                status.has_line_error() == (bytes[1] & LINE_ERROR_MASK != 0),
                "the line error"
            );
        } else {
            assert!(len < 2, "only a short transfer is refused");
        }
        kani::cover!(len >= 2);
    }

    /// Falsification: replayable `falsifications/vendor_serial.ftdi.verification.the_match_is_total_and_accepts_only_a_bulk_pair.patch`
    /// **The match is total and accepts only a bulk pair**: for every 32-byte configuration in one
    /// interface's shape with the vendor class fixed, and every prefix of it, `find` never panics.
    /// What it accepts is an interface at alternate setting 0 with a bulk `IN` and a bulk `OUT`
    /// endpoint, each numbered above 0 with packets of at least a byte, on port 0 for a
    /// single-port part and port 1 plus the interface for a multi-port one. A refused
    /// configuration is refused as one of the walk's own refusals or as no interface.
    #[kani::proof]
    #[kani::unwind(8)]
    fn the_match_is_total_and_accepts_only_a_bulk_pair() {
        let mut bytes: [u8; 32] = kani::any();
        let shape: [(usize, u8, u8); 4] = [(0, 9, 2), (9, 9, 4), (18, 7, 5), (25, 7, 5)];
        for (offset, length, kind) in shape {
            bytes[offset] = length;
            bytes[offset + 1] = kind;
        }
        bytes[14] = 0xff;
        let len: usize = kani::any();
        kani::assume(len <= bytes.len());
        let single_port: bool = kani::any();
        let (product, release) = if single_port {
            (0x6001, 0x0600)
        } else {
            (0x6010, 0x0700)
        };
        let found = find(0x0403, product, release, &bytes[..len]);
        match &found {
            Ok(serial) => {
                assert!(serial.interface() == bytes[11], "the interface number");
                if single_port {
                    assert!(serial.port() == 0, "port 0 on a single-port part");
                } else {
                    assert!(
                        u16::from(serial.port()) == u16::from(bytes[11]) + 1,
                        "port 1 for the first interface"
                    );
                }
                assert!(serial.bulk_in_endpoint() & 0x80 != 0, "bulk IN");
                assert!(serial.bulk_in_endpoint() & 0x0f != 0, "not endpoint zero");
                assert!(serial.bulk_out_endpoint() & 0x80 == 0, "bulk OUT");
                assert!(serial.bulk_out_endpoint() & 0x0f != 0, "not endpoint zero");
                assert!(
                    serial.bulk_in_maximum_packet_size_bytes() != 0
                        && serial.bulk_out_maximum_packet_size_bytes() != 0,
                    "packets of a byte or more"
                );
            }
            Err(refusal) => {
                assert!(
                    matches!(
                        refusal,
                        super::FtdiError::Descriptor(_) | super::FtdiError::NoSerialInterface
                    ),
                    "a refusal the walk or the match names"
                );
            }
        }
        kani::cover!(found.is_ok());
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
            port: 6,
            bulk_in_endpoint: 0x85,
            bulk_in_maximum_packet_size_bytes: 512,
            bulk_out_endpoint: 0x05,
            bulk_out_maximum_packet_size_bytes: 513,
            chip: Chip::Ft232H,
        };
        assert_eq!(value.configuration_value(), 3);
        assert_eq!(value.interface(), 4);
        assert_eq!(value.port(), 6);
        assert_eq!(value.bulk_in_endpoint(), 0x85);
        assert_eq!(value.bulk_in_maximum_packet_size_bytes(), 512);
        assert_eq!(value.bulk_out_endpoint(), 0x05);
        assert_eq!(value.bulk_out_maximum_packet_size_bytes(), 513);
        assert_eq!(value.chip(), Chip::Ft232H);
    }
}
