//! **A serial adapter on a `WinChipHead` CH340 or CH341 chip** (`WinChipHead`'s CH341 datasheet,
//! `CH341DS1`, called the CH341 datasheet below).
//!
//! A `CH34x` serial part is a vendor-specific interface of class `0xff` at alternate setting 0 with
//! a bulk `IN` and a bulk `OUT` endpoint, and usually an interrupt `IN` endpoint that reports the
//! modem lines. The chip has no request for each setting: [`Serial::write_register_pair`](crate::vendor_serial::ch34x::Serial::write_register_pair) writes
//! two of its registers in one vendor request, and every setting is a pair.
//!
//! - [`Serial::set_baud_rate`](crate::vendor_serial::ch34x::Serial::set_baud_rate) writes the prescaler and divisor registers, which
//!   [`BaudDivisor`](crate::vendor_serial::ch34x::BaudDivisor) computes from the 12 MHz oscillator: the rate is 12,000,000 divided by the
//!   prescaler and the divisor.
//! - [`Serial::set_line_control`](crate::vendor_serial::ch34x::Serial::set_line_control) writes the two line control registers: data bits, parity, stop
//!   bits and the receiver and transmitter enables.
//! - [`Serial::set_flow_control`](crate::vendor_serial::ch34x::Serial::set_flow_control) writes the flow control register: none or request to send and
//!   clear to send.
//! - [`Serial::set_control_lines`](crate::vendor_serial::ch34x::Serial::set_control_lines) raises or lowers the data terminal ready (DTR) and request to
//!   send (RTS) lines through `MODEM_CTRL`.
//! - [`Serial::read_status_registers`](crate::vendor_serial::ch34x::Serial::read_status_registers) reads the two status registers, and
//!   [`Status::parse_interrupt`](crate::vendor_serial::ch34x::Status::parse_interrupt) reads the four-byte packet the interrupt endpoint sends. Both
//!   report the modem lines, which the chip sends inverted.
//!
//! The requests are OpenBSD's `uchcom` in shape and the register arithmetic is the CH341
//! datasheet's, written from the arithmetic and the published rates and copying no driver text.
//! [`find`](crate::vendor_serial::ch34x::find) matches the interface and the part.

use crate::descriptor::DescriptorError;
use crate::request::{Direction, Recipient, RequestKind, RequestType, SetupPacket};
use crate::vendor_serial::{LineSettings, StopBits, find_serial_interface};

/// `WinChipHead`'s vendor id, which the CH340 and CH341 report.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const VENDOR_ID: u16 = 0x1a86;
/// The product id of the CH340.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const CH340_PRODUCT_ID: u16 = 0x7523;
/// The product id of the CH341A.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const CH341_PRODUCT_ID: u16 = 0x5523;
/// The vendor id older CH341A parts report, which is `WinChipHead`'s previous id.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const OLD_VENDOR_ID: u16 = 0x4348;
/// The vendor request `CH341_REQ_READ_VERSION` (`0x5f`).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CH341_REQ_READ_VERSION")]
pub const READ_VERSION: u8 = 0x5f;
/// The vendor request `CH341_REQ_READ_REG` (`0x95`), which reads up to two registers.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CH341_REQ_READ_REG")]
pub const READ_REGISTERS: u8 = 0x95;
/// The vendor request `CH341_REQ_WRITE_REG` (`0x9a`), which writes two registers in one request.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CH341_REQ_WRITE_REG")]
pub const WRITE_REGISTERS: u8 = 0x9a;
/// The vendor request `CH341_REQ_SERIAL_INIT` (`0xa1`), which the driver sends before the first
/// setting.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CH341_REQ_SERIAL_INIT")]
pub const SERIAL_INITIALIZE: u8 = 0xa1;
/// The vendor request `CH341_REQ_MODEM_CTRL` (`0xa4`), which raises or lowers the control lines.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CH341_REQ_MODEM_CTRL")]
pub const MODEM_CONTROL: u8 = 0xa4;

/// The register `CH341_REG_STAT1` (`0x06`): the modem status.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CH341_REG_STAT1")]
pub const STATUS_1_REGISTER: u8 = 0x06;
/// The register `CH341_REG_STAT2` (`0x07`): the second status register.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CH341_REG_STAT2")]
pub const STATUS_2_REGISTER: u8 = 0x07;
/// The register `CH341_REG_PRESCALER` (`0x12`).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CH341_REG_PRESCALER")]
pub const PRESCALER_REGISTER: u8 = 0x12;
/// The register `CH341_REG_DIVISOR` (`0x13`).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CH341_REG_DIVISOR")]
pub const DIVISOR_REGISTER: u8 = 0x13;
/// The register `CH341_REG_LCR` (`0x18`).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CH341_REG_LCR")]
pub const LINE_CONTROL_REGISTER: u8 = 0x18;
/// The register `CH341_REG_LCR2` (`0x25`).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CH341_REG_LCR2")]
pub const LINE_CONTROL_2_REGISTER: u8 = 0x25;
/// The register `CH341_REG_FLOW_CTL` (`0x27`).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CH341_REG_FLOW_CTL")]
pub const FLOW_CONTROL_REGISTER: u8 = 0x27;

/// The line control bit `CH341_LCR_ENABLE_RX`: the receiver runs.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CH341_LCR_ENABLE_RX")]
pub const RECEIVE_ENABLE_MASK: u8 = 0x80;
/// The line control bit `CH341_LCR_ENABLE_TX`: the transmitter runs.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CH341_LCR_ENABLE_TX")]
pub const TRANSMIT_ENABLE_MASK: u8 = 0x40;
/// The line control bit `CH341_LCR_MARK_SPACE`: the parity is mark or space, with
/// [`EVEN_PARITY_MASK`].
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CH341_LCR_MARK_SPACE")]
pub const MARK_SPACE_MASK: u8 = 0x20;
/// The line control bit `CH341_LCR_PAR_EVEN`: the parity is even.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CH341_LCR_PAR_EVEN")]
pub const EVEN_PARITY_MASK: u8 = 0x10;
/// The line control bit `CH341_LCR_ENABLE_PAR`: the parity bit runs.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CH341_LCR_ENABLE_PAR")]
pub const PARITY_ENABLE_MASK: u8 = 0x08;
/// The line control bit `CH341_LCR_STOP_BITS_2`: two stop bits.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CH341_LCR_STOP_BITS_2")]
pub const TWO_STOP_BITS_MASK: u8 = 0x04;
/// The line control bits `CH341_LCR_CS5` to `CH341_LCR_CS8`: the data bits, minus five.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CH341_LCR_CS8")]
pub const DATA_BITS_MASK: u8 = 0x03;

/// The flow control value `CH341_FLOW_CTL_NONE`.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CH341_FLOW_CTL_NONE")]
pub const FLOW_CONTROL_NONE: u8 = 0x00;
/// The flow control value `CH341_FLOW_CTL_RTSCTS`: the request to send (RTS) and clear to
/// send (CTS) handshake.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CH341_FLOW_CTL_RTSCTS", alias = "RTS_CTS")]
pub const FLOW_CONTROL_REQUEST_TO_SEND_CLEAR_TO_SEND: u8 = 0x01;

/// The modem control bit `CH341_BIT_DTR` (`0x20`), which the request sends inverted.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CH341_BIT_DTR")]
pub const DATA_TERMINAL_READY_MASK: u8 = 0x20;
/// The modem control bit `CH341_BIT_RTS` (`0x40`), which the request sends inverted.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CH341_BIT_RTS")]
pub const REQUEST_TO_SEND_MASK: u8 = 0x40;

/// The status bit `CH341_BIT_CTS`: clear to send.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CH341_BIT_CTS")]
pub const CLEAR_TO_SEND_MASK: u8 = 0x01;
/// The status bit `CH341_BIT_DSR`: data set ready.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CH341_BIT_DSR")]
pub const DATA_SET_READY_MASK: u8 = 0x02;
/// The status bit `CH341_BIT_RI`: ring indicator.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CH341_BIT_RI")]
pub const RING_INDICATOR_MASK: u8 = 0x04;
/// The status bit `CH341_BIT_DCD`: carrier detect.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CH341_BIT_DCD")]
pub const CARRIER_DETECT_MASK: u8 = 0x08;
/// The interrupt packet's `CH341_MULT_STAT` bit (`0x04`) in byte 1: more than one change since
/// the last packet.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CH341_MULT_STAT")]
pub const MULTIPLE_CHANGES_MASK: u8 = 0x04;

/// The rate the prescaler and divisor divide, in hertz: the CH340's 12 MHz oscillator.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const OSCILLATOR_HERTZ: u32 = 12_000_000;
/// How many bytes an interrupt `IN` packet holds.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const INTERRUPT_STATUS_BYTES: usize = 4;
/// How many bytes a status register read answers, which is the two registers.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const REGISTER_STATUS_BYTES: usize = 2;

/// Whether `vendor_id` and `product_id` name a CH340 or CH341 part this module drives.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[must_use]
pub const fn is_serial_adapter(vendor_id: u16, product_id: u16) -> bool {
    matches!(
        (vendor_id, product_id),
        (VENDOR_ID, CH340_PRODUCT_ID | CH341_PRODUCT_ID)
            | (OLD_VENDOR_ID, CH341_PRODUCT_ID)
            | (0x9986, CH340_PRODUCT_ID)
            | (0x2184, 0x0057)
    )
}

/// **Why a `CH34x` serial adapter was not found, or a setting was not built.**
///
/// A later release may add a refusal, or a field to one, so a `match` on it ends in a wildcard
/// arm and a pattern on a variant's fields ends in `..`.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Ch34xError {
    /// The configuration itself was refused, before the interface was found.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Descriptor(DescriptorError),
    /// The vendor and product id are not one of the parts in this module.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    NotCh34x,
    /// The configuration has no vendor-specific interface with a bulk `IN` and a bulk `OUT`
    /// endpoint.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    NoSerialInterface,
    /// No prescaler and divisor reach the rate.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    NoBaudDivisor {
        /// The rate asked for.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        bits_per_second: u32,
    },
    /// The part takes one or two stop bits and no 1.5.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    UnsupportedStopBits {
        /// The stop bits asked for.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        stop_bits: StopBits,
    },
}

impl From<DescriptorError> for Ch34xError {
    /// The configuration's own refusal, as [`Ch34xError::Descriptor`].
    fn from(refusal: DescriptorError) -> Ch34xError {
        Ch34xError::Descriptor(refusal)
    }
}

/// One line in lower case with no closing period, naming the field a variant carries.
impl core::fmt::Display for Ch34xError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Descriptor(refusal) => refusal.fmt(f),
            Self::NotCh34x => f.write_str("not a CH34x serial adapter"),
            Self::NoSerialInterface => {
                f.write_str("no vendor interface with a bulk in and a bulk out endpoint")
            }
            Self::NoBaudDivisor { bits_per_second } => {
                write!(f, "no divisor for {bits_per_second} bits per second")
            }
            Self::UnsupportedStopBits { stop_bits } => match stop_bits {
                StopBits::One => f.write_str("unsupported stop bits one"),
                StopBits::OneAndAHalf => f.write_str("unsupported stop bits one and a half"),
                StopBits::Two => f.write_str("unsupported stop bits two"),
            },
        }
    }
}

impl core::error::Error for Ch34xError {}

/// **A `CH34x` serial adapter: its interface and its bulk endpoints.** Only [`find`] builds one.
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

    /// The interface number.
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

    /// **`CH341_REQ_SERIAL_INIT`**: the request the driver sends once, before the first setting.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn initialize(&self) -> SetupPacket {
        self.request(SERIAL_INITIALIZE, 0, 0, 0)
    }

    /// **`CH341_REQ_READ_VERSION`**: the part answers two bytes, whose first names its version.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn read_version(&self) -> SetupPacket {
        self.request_with_direction(Direction::DeviceToHost, READ_VERSION, 0, 0, 2)
    }

    /// **`CH341_REQ_WRITE_REG` for the prescaler and divisor**, which [`divisor`] computes.
    ///
    /// # Errors
    ///
    /// [`Ch34xError::NoBaudDivisor`] for a rate no prescaler and divisor reach.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn set_baud_rate(&self, bits_per_second: u32) -> Result<SetupPacket, Ch34xError> {
        let divisor = divisor(bits_per_second)?;
        Ok(self.write_register_pair(
            PRESCALER_REGISTER,
            divisor.prescaler_register(),
            DIVISOR_REGISTER,
            divisor.divisor_register(),
        ))
    }

    /// **`CH341_REQ_WRITE_REG` for the two line control registers**, which carry the data bits,
    /// parity, stop bits and the receiver and transmitter enables.
    ///
    /// # Errors
    ///
    /// [`Ch34xError::UnsupportedStopBits`] for 1.5 stop bits, which the part does not take.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn set_line_control(&self, settings: &LineSettings) -> Result<SetupPacket, Ch34xError> {
        let value = line_control_value(settings)?;
        Ok(self.write_register_pair(LINE_CONTROL_REGISTER, value, LINE_CONTROL_2_REGISTER, 0))
    }

    /// **`CH341_REQ_WRITE_REG` for the flow control register**, twice, which is how the part takes
    /// a setting of one register: none or request to send and clear to send.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn set_flow_control(&self, hardware: bool) -> SetupPacket {
        let value = if hardware {
            FLOW_CONTROL_REQUEST_TO_SEND_CLEAR_TO_SEND
        } else {
            FLOW_CONTROL_NONE
        };
        self.write_register_pair(FLOW_CONTROL_REGISTER, value, FLOW_CONTROL_REGISTER, value)
    }

    /// **`CH341_REQ_MODEM_CTRL`**: raises or lowers the data terminal ready (DTR) and request to
    /// send (RTS) lines. The part takes the complement of the two bits.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn set_control_lines(&self, lines: crate::vendor_serial::ControlLines) -> SetupPacket {
        let mut value = 0;
        if lines.data_terminal_ready {
            value |= DATA_TERMINAL_READY_MASK;
        }
        if lines.request_to_send {
            value |= REQUEST_TO_SEND_MASK;
        }
        self.request(MODEM_CONTROL, !u16::from(value), 0, 0)
    }

    /// **`CH341_REQ_READ_REG` for the two status registers**: the part answers two bytes, whose
    /// first [`Status::parse_registers`] reads.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn read_status_registers(&self) -> SetupPacket {
        self.request_with_direction(
            Direction::DeviceToHost,
            READ_REGISTERS,
            u16::from(STATUS_1_REGISTER) + (u16::from(STATUS_2_REGISTER) << 8),
            0,
            REGISTER_STATUS_BYTES as u16,
        )
    }

    /// **`CH341_REQ_WRITE_REG`**: writes `value_1` to `register_1` and `value_2` to `register_2` in
    /// one request. The register numbers go in `wValue` and the values in `wIndex`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn write_register_pair(
        &self,
        register_1: u8,
        value_1: u8,
        register_2: u8,
        value_2: u8,
    ) -> SetupPacket {
        self.request(
            WRITE_REGISTERS,
            u16::from(register_1) + (u16::from(register_2) << 8),
            u16::from(value_1) + (u16::from(value_2) << 8),
            0,
        )
    }

    /// A vendor request to the part, in `direction`, with its `wIndex` and length.
    const fn request_with_direction(
        &self,
        direction: Direction,
        request: u8,
        value: u16,
        index: u16,
        length_bytes: u16,
    ) -> SetupPacket {
        SetupPacket {
            request_type: RequestType::new(direction, RequestKind::Vendor, Recipient::Device),
            request,
            value,
            index,
            length_bytes,
        }
    }

    /// A host-to-device vendor request to the part.
    const fn request(&self, request: u8, value: u16, index: u16, length: u16) -> SetupPacket {
        self.request_with_direction(Direction::HostToDevice, request, value, index, length)
    }
}

/// **The prescaler and divisor a `CH34x` baud generator takes.** The rate is
/// [`OSCILLATOR_HERTZ`] divided by both.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BaudDivisor {
    /// The prescaler, one of 1, 2, 8, 16, 64, 128, 512 and 1024.
    prescaler: u16,
    /// The divisor, 2 to 256.
    divisor: u16,
}

impl BaudDivisor {
    /// The prescaler, one of 1, 2, 8, 16, 64, 128, 512 and 1024.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn prescaler(&self) -> u16 {
        self.prescaler
    }

    /// The divisor, 2 to 256.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn divisor(&self) -> u16 {
        self.divisor
    }

    /// The byte the prescaler register takes: the complement of the prescaler's three selector
    /// bits, with bit 7 set so the part does not wait for a full packet before it reports.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn prescaler_register(&self) -> u8 {
        let selector = match self.prescaler {
            1 => 0b111,
            2 => 0b011,
            8 => 0b110,
            16 => 0b010,
            64 => 0b101,
            128 => 0b001,
            512 => 0b100,
            _ => 0b000,
        };
        selector + 0x80
    }

    /// The byte the divisor register takes: 256 minus the divisor, so a divisor of 256 is 0.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn divisor_register(&self) -> u8 {
        (256 - self.divisor) as u8
    }

    /// The rate the pair reaches, in bits per second.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn bits_per_second(&self) -> u32 {
        OSCILLATOR_HERTZ / (self.prescaler as u32 * self.divisor as u32)
    }
}

/// **The prescaler and divisor for `bits_per_second`**, or [`Ch34xError::NoBaudDivisor`].
///
/// The CH341 datasheet gives the rate as 12,000,000 divided by the prescaler and the divisor, with
/// the prescaler one of 1, 2, 8, 16, 64, 128, 512 and 1024 and the divisor from 2 to 256. A
/// prescaler of 1 doubles the divisors from 2 to 8, so those are passed over. The prescalers are
/// tried from the smallest, so the divisor is as large as it can be and the rate as near as it
/// can be.
///
/// # Errors
///
/// [`Ch34xError::NoBaudDivisor`] below 46 or above 3,000,000 bits per second, and any rate no pair
/// reaches.
///
/// # Examples
///
/// ```
/// use universal_serial_bus_host::vendor_serial::ch34x::divisor;
///
/// let divisor = divisor(115_200).unwrap();
/// assert_eq!((divisor.prescaler(), divisor.divisor()), (1, 104));
/// assert_eq!(divisor.prescaler_register(), 0x87);
/// assert_eq!(divisor.divisor_register(), 0x98);
/// assert_eq!(divisor.bits_per_second(), 115_384);
/// ```
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub fn divisor(bits_per_second: u32) -> Result<BaudDivisor, Ch34xError> {
    /// The prescalers, in the order the arithmetic tries them.
    const PRESCALERS: [u16; 8] = [1, 2, 8, 16, 64, 128, 512, 1024];
    if !(46..=3_000_000).contains(&bits_per_second) {
        return Err(Ch34xError::NoBaudDivisor { bits_per_second });
    }
    for prescaler in PRESCALERS {
        let scaled = u64::from(prescaler) * u64::from(bits_per_second);
        let divisor = (2 * u64::from(OSCILLATOR_HERTZ) / scaled).div_ceil(2);
        if prescaler == 1 && divisor <= 8 {
            continue;
        }
        if (2..=256).contains(&divisor) {
            return Ok(BaudDivisor {
                prescaler,
                divisor: divisor as u16,
            });
        }
    }
    Err(Ch34xError::NoBaudDivisor { bits_per_second })
}

/// The line control byte for `settings`: the receiver and transmitter enables, the data bits, the
/// parity and the stop bits (CH341 datasheet, the line control register).
///
/// # Errors
///
/// [`Ch34xError::UnsupportedStopBits`] for 1.5 stop bits.
fn line_control_value(settings: &LineSettings) -> Result<u8, Ch34xError> {
    let stop_bits = match settings.stop_bits() {
        StopBits::One => 0,
        StopBits::OneAndAHalf => {
            return Err(Ch34xError::UnsupportedStopBits {
                stop_bits: StopBits::OneAndAHalf,
            });
        }
        StopBits::Two => TWO_STOP_BITS_MASK,
    };
    let parity = match settings.parity() {
        crate::vendor_serial::Parity::None => 0,
        crate::vendor_serial::Parity::Odd => PARITY_ENABLE_MASK,
        crate::vendor_serial::Parity::Even => PARITY_ENABLE_MASK + EVEN_PARITY_MASK,
        crate::vendor_serial::Parity::Mark => PARITY_ENABLE_MASK + MARK_SPACE_MASK,
        crate::vendor_serial::Parity::Space => {
            PARITY_ENABLE_MASK + MARK_SPACE_MASK + EVEN_PARITY_MASK
        }
    };
    // The fields do not overlap, so a sum is the same as a bitwise or and the arithmetic mutants
    // are detectable.
    Ok(
        RECEIVE_ENABLE_MASK
            + TRANSMIT_ENABLE_MASK
            + (settings.data_bits() - 5)
            + parity
            + stop_bits,
    )
}

/// **Why a status packet is not a `CH34x` status**: it is shorter than the packet the endpoint or
/// the register read sends.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum StatusError {
    /// An interrupt packet shorter than [`INTERRUPT_STATUS_BYTES`].
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    InterruptTooShort {
        /// How many bytes there were.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        received_length_bytes: usize,
    },
    /// A status register reply shorter than [`REGISTER_STATUS_BYTES`].
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    RegistersTooShort {
        /// How many bytes there were.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        received_length_bytes: usize,
    },
}

/// One line in lower case with no closing period, naming the length that broke the rule.
impl core::fmt::Display for StatusError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::InterruptTooShort {
                received_length_bytes,
            } => write!(
                f,
                "an interrupt status of {received_length_bytes} bytes, not 4"
            ),
            Self::RegistersTooShort {
                received_length_bytes,
            } => write!(
                f,
                "a status register reply of {received_length_bytes} bytes, not 2"
            ),
        }
    }
}

impl core::error::Error for StatusError {}

/// **The modem lines a `CH34x` part reports**, which it sends inverted: a clear bit is an asserted
/// line.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Status {
    lines: u8,
    multiple_changes: bool,
}

impl Status {
    /// Read the four-byte packet the interrupt `IN` endpoint sends. Byte 1 bit 2 says more than
    /// one line changed since the last packet, and byte 2's low nibble holds the lines inverted.
    ///
    /// # Errors
    ///
    /// [`StatusError::InterruptTooShort`] for fewer than [`INTERRUPT_STATUS_BYTES`] bytes.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::vendor_serial::ch34x::Status;
    ///
    /// let status = Status::parse_interrupt(&[0x00, 0x00, 0xfe, 0x00]).unwrap();
    /// assert!(status.has_clear_to_send());
    /// assert!(!status.has_data_set_ready());
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn parse_interrupt(packet: &[u8]) -> Result<Status, StatusError> {
        let Some(bytes) = packet.get(..INTERRUPT_STATUS_BYTES) else {
            return Err(StatusError::InterruptTooShort {
                received_length_bytes: packet.len(),
            });
        };
        Ok(Status {
            lines: !bytes[2] & 0x0f,
            multiple_changes: bytes[1] & MULTIPLE_CHANGES_MASK != 0,
        })
    }

    /// Read the reply to [`Serial::read_status_registers`]: two bytes, whose first holds the lines
    /// inverted.
    ///
    /// # Errors
    ///
    /// [`StatusError::RegistersTooShort`] for fewer than [`REGISTER_STATUS_BYTES`] bytes.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn parse_registers(reply: &[u8]) -> Result<Status, StatusError> {
        let Some(bytes) = reply.get(..REGISTER_STATUS_BYTES) else {
            return Err(StatusError::RegistersTooShort {
                received_length_bytes: reply.len(),
            });
        };
        Ok(Status {
            lines: !bytes[0] & 0x0f,
            multiple_changes: false,
        })
    }

    /// The four line bits, asserted high after the chip's inversion.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn line_bits(&self) -> u8 {
        self.lines
    }

    /// Whether more than one line changed since the last interrupt packet.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn has_multiple_changes(&self) -> bool {
        self.multiple_changes
    }

    /// Whether clear to send was asserted.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn has_clear_to_send(&self) -> bool {
        self.lines & CLEAR_TO_SEND_MASK != 0
    }

    /// Whether data set ready was asserted.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn has_data_set_ready(&self) -> bool {
        self.lines & DATA_SET_READY_MASK != 0
    }

    /// Whether the ring indicator was asserted.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn has_ring_indicator(&self) -> bool {
        self.lines & RING_INDICATOR_MASK != 0
    }

    /// Whether the carrier was detected.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn has_carrier_detect(&self) -> bool {
        self.lines & CARRIER_DETECT_MASK != 0
    }
}

/// **Find a `CH34x` serial interface in a configuration.**
///
/// # Errors
///
/// [`Ch34xError::NotCh34x`] for a vendor and product id this module does not drive,
/// [`Ch34xError::Descriptor`] for what the walk refuses, and [`Ch34xError::NoSerialInterface`] when
/// no vendor interface holds a bulk pair.
///
/// # Examples
///
/// ```
/// use universal_serial_bus_host::vendor_serial::ch34x::find;
///
/// let configuration = [
///     9, 2, 32, 0, 1, 1, 0, 0x80, 50, // configuration 1, 32 bytes
///     9, 4, 0, 0, 2, 0xff, 0, 0, 0, // interface 0: vendor specific, two endpoints
///     7, 5, 0x82, 2, 32, 0, 0, // endpoint 2 `IN`, bulk
///     7, 5, 0x02, 2, 32, 0, 0, // endpoint 2 `OUT`, bulk
/// ];
/// let serial = find(0x1a86, 0x7523, &configuration).unwrap();
/// assert_eq!(serial.interface(), 0);
/// assert_eq!(serial.bulk_in_endpoint(), 0x82);
/// ```
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub fn find(vendor_id: u16, product_id: u16, configuration: &[u8]) -> Result<Serial, Ch34xError> {
    if !is_serial_adapter(vendor_id, product_id) {
        return Err(Ch34xError::NotCh34x);
    }
    let Some(found) = find_serial_interface(configuration)? else {
        return Err(Ch34xError::NoSerialInterface);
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
    use crate::vendor_serial::{ControlLines, LineSettings, Parity};

    /// A CH340 interface: vendor class, one bulk pair.
    const SERIAL: [u8; 32] = [
        9, 2, 32, 0, 1, 1, 0, 0x80, 50, //
        9, 4, 0, 0, 2, 0xff, 0, 0, 0, //
        7, 5, 0x82, 2, 32, 0, 0, //
        7, 5, 0x02, 2, 32, 0, 0,
    ];

    #[test]
    fn the_finder_answers_the_interface() {
        for (vendor_id, product_id) in [
            (0x1a86, 0x7523),
            (0x1a86, 0x5523),
            (0x4348, 0x5523),
            (0x9986, 0x7523),
            (0x2184, 0x0057),
        ] {
            let serial = find(vendor_id, product_id, &SERIAL).unwrap();
            assert_eq!(serial.configuration_value(), 1);
            assert_eq!(serial.interface(), 0);
            assert_eq!(serial.bulk_in_endpoint(), 0x82);
            assert_eq!(serial.bulk_out_endpoint(), 0x02);
        }
    }

    #[test]
    fn the_finder_refuses_another_vendor_and_no_pair() {
        assert_eq!(find(0x10c4, 0xea60, &SERIAL), Err(Ch34xError::NotCh34x));
        let mut configuration = SERIAL;
        configuration[14] = 0x03;
        assert_eq!(
            find(0x1a86, 0x7523, &configuration),
            Err(Ch34xError::NoSerialInterface)
        );
        let mut configuration = SERIAL;
        configuration[19] = 3;
        assert_eq!(
            find(0x1a86, 0x7523, &configuration),
            Err(Ch34xError::NoSerialInterface)
        );
    }

    #[test]
    fn the_divisor_reaches_every_published_rate_within_the_vendor_s_error() {
        for bits_per_second in [
            300u32, 600, 1200, 1800, 2400, 4800, 9600, 14_400, 19_200, 28_800, 38_400, 57_600,
            115_200, 230_400, 460_800, 921_600, 1_000_000, 1_500_000, 2_000_000, 3_000_000,
        ] {
            let divisor = divisor(bits_per_second).unwrap();
            assert!((2..=256).contains(&divisor.divisor()));
            assert_eq!(
                divisor.bits_per_second(),
                OSCILLATOR_HERTZ / (u32::from(divisor.prescaler()) * u32::from(divisor.divisor()))
            );
            let error = (i64::from(divisor.bits_per_second()) - i64::from(bits_per_second)).abs()
                * 10_000
                / i64::from(bits_per_second);
            assert!(
                error <= 20,
                "{bits_per_second}: {error} hundredths of a percent"
            );
            // The prescaler register's three selector bits are complemented, and bit 7 is set.
            assert_eq!(divisor.prescaler_register() & 0x80, 0x80);
            assert_eq!(divisor.divisor_register(), (256 - divisor.divisor()) as u8);
        }
        // The pairs the CH341 datasheet lists for its common rates.
        for (bits_per_second, prescaler, divisor_value) in [
            (9600u32, 8u16, 156u16),
            (115_200, 1, 104),
            (921_600, 1, 13),
            (3_000_000, 2, 2),
        ] {
            let divisor = divisor(bits_per_second).unwrap();
            assert_eq!(
                (divisor.prescaler(), divisor.divisor()),
                (prescaler, divisor_value),
                "{bits_per_second}"
            );
        }
    }

    #[test]
    fn the_prescaler_register_names_each_prescaler() {
        for (prescaler, register) in [
            (1u16, 0x87u8),
            (2, 0x83),
            (8, 0x86),
            (16, 0x82),
            (64, 0x85),
            (128, 0x81),
            (512, 0x84),
            (1024, 0x80),
        ] {
            let divisor = BaudDivisor {
                prescaler,
                divisor: 2,
            };
            assert_eq!(divisor.prescaler_register(), register, "{prescaler}");
            assert_eq!(divisor.divisor_register(), 254);
        }
        // The lowest rate reaches the 1024 prescaler.
        assert_eq!(divisor(46).unwrap().prescaler(), 1024);
    }

    #[test]
    fn the_divisor_refuses_a_rate_outside_the_chip_s_range() {
        for bits_per_second in [0, 1, 45, 46, 3_000_000, 3_000_001, u32::MAX] {
            let answer = divisor(bits_per_second);
            if (46..=3_000_000).contains(&bits_per_second) {
                assert!(answer.is_ok(), "{bits_per_second}");
            } else {
                assert_eq!(
                    answer,
                    Err(Ch34xError::NoBaudDivisor { bits_per_second }),
                    "{bits_per_second}"
                );
            }
        }
    }

    #[test]
    fn the_line_control_is_laid_out_as_the_part_takes_it() {
        let value = |data_bits, parity, stop_bits| {
            line_control_value(&LineSettings::new(data_bits, parity, stop_bits).unwrap())
        };
        assert_eq!(value(8, Parity::None, StopBits::One), Ok(0xc3));
        assert_eq!(value(7, Parity::Odd, StopBits::Two), Ok(0xce));
        assert_eq!(value(6, Parity::Even, StopBits::One), Ok(0xd9));
        assert_eq!(value(5, Parity::Mark, StopBits::Two), Ok(0xec));
        assert_eq!(value(8, Parity::Space, StopBits::One), Ok(0xfb));
        assert_eq!(
            value(8, Parity::None, StopBits::OneAndAHalf),
            Err(Ch34xError::UnsupportedStopBits {
                stop_bits: StopBits::OneAndAHalf
            })
        );
        for data_bits in 5..=8 {
            for parity in [
                Parity::None,
                Parity::Odd,
                Parity::Even,
                Parity::Mark,
                Parity::Space,
            ] {
                for stop_bits in [StopBits::One, StopBits::Two] {
                    let packed = value(data_bits, parity, stop_bits).unwrap();
                    assert_eq!(packed & DATA_BITS_MASK, data_bits - 5);
                    assert!(packed & RECEIVE_ENABLE_MASK != 0);
                    assert!(packed & TRANSMIT_ENABLE_MASK != 0);
                }
            }
        }
    }

    #[test]
    fn the_requests_are_laid_out_as_the_ch341_datasheet_says() {
        let serial = find(0x1a86, 0x7523, &SERIAL).unwrap();
        assert_eq!(
            serial.initialize().to_le_bytes(),
            [0x40, 0xa1, 0, 0, 0, 0, 0, 0]
        );
        assert_eq!(
            serial.read_version().to_le_bytes(),
            [0xc0, 0x5f, 0, 0, 0, 0, 2, 0]
        );
        assert_eq!(
            serial.set_baud_rate(115_200).unwrap().to_le_bytes(),
            [0x40, 0x9a, 0x12, 0x13, 0x87, 0x98, 0, 0]
        );
        let settings = LineSettings::new(8, Parity::None, StopBits::One).unwrap();
        assert_eq!(
            serial.set_line_control(&settings).unwrap().to_le_bytes(),
            [0x40, 0x9a, 0x18, 0x25, 0xc3, 0x00, 0, 0]
        );
        assert_eq!(
            serial.set_flow_control(true).to_le_bytes(),
            [0x40, 0x9a, 0x27, 0x27, 1, 1, 0, 0]
        );
        assert_eq!(
            serial.set_flow_control(false).to_le_bytes(),
            [0x40, 0x9a, 0x27, 0x27, 0, 0, 0, 0]
        );
        assert_eq!(
            serial
                .set_control_lines(ControlLines {
                    data_terminal_ready: true,
                    request_to_send: false,
                })
                .to_le_bytes(),
            [0x40, 0xa4, 0xdf, 0xff, 0, 0, 0, 0]
        );
        assert_eq!(
            serial
                .set_control_lines(ControlLines {
                    data_terminal_ready: false,
                    request_to_send: true,
                })
                .to_le_bytes(),
            [0x40, 0xa4, 0xbf, 0xff, 0, 0, 0, 0]
        );
        assert_eq!(
            serial.read_status_registers().to_le_bytes(),
            [0xc0, 0x95, 0x06, 0x07, 0, 0, 2, 0]
        );
        assert_eq!(
            serial
                .write_register_pair(0x12, 0x86, 0x13, 0x64)
                .to_le_bytes(),
            [0x40, 0x9a, 0x12, 0x13, 0x86, 0x64, 0, 0]
        );
    }

    #[test]
    fn the_status_reads_each_line_and_the_multiple_change_bit() {
        let readers: [fn(&Status) -> bool; 4] = [
            Status::has_clear_to_send,
            Status::has_data_set_ready,
            Status::has_ring_indicator,
            Status::has_carrier_detect,
        ];
        for (index, bit) in [0x01u8, 0x02, 0x04, 0x08].into_iter().enumerate() {
            // The chip sends the lines inverted, so a clear bit is an asserted line.
            let status = Status::parse_interrupt(&[0, 0, !bit, 0]).unwrap();
            assert_eq!(status.line_bits(), bit);
            for (other, read) in readers.iter().enumerate() {
                assert_eq!(read(&status), other == index, "bit {bit}, reader {other}");
            }
            let status = Status::parse_registers(&[!bit, 0]).unwrap();
            assert_eq!(status.line_bits(), bit);
            for (other, read) in readers.iter().enumerate() {
                assert_eq!(read(&status), other == index, "bit {bit}, reader {other}");
            }
        }
        let status = Status::parse_interrupt(&[0, MULTIPLE_CHANGES_MASK, 0xff, 0]).unwrap();
        assert!(status.has_multiple_changes());
        let status = Status::parse_registers(&[0xff, 0]).unwrap();
        assert!(!status.has_multiple_changes());
        let status = Status::parse_interrupt(&[0, 0, 0xff, 0]).unwrap();
        assert!(!status.has_multiple_changes());
        assert_eq!(
            Status::parse_interrupt(&[0, 0, 0]),
            Err(StatusError::InterruptTooShort {
                received_length_bytes: 3
            })
        );
        assert_eq!(
            Status::parse_registers(&[0]),
            Err(StatusError::RegistersTooShort {
                received_length_bytes: 1
            })
        );
    }

    #[test]
    fn the_refusals_print_one_line_each() {
        assert_eq!(
            Ch34xError::NotCh34x.to_string(),
            "not a CH34x serial adapter"
        );
        assert_eq!(
            Ch34xError::NoSerialInterface.to_string(),
            "no vendor interface with a bulk in and a bulk out endpoint"
        );
        assert_eq!(
            Ch34xError::NoBaudDivisor { bits_per_second: 0 }.to_string(),
            "no divisor for 0 bits per second"
        );
        for (stop_bits, message) in [
            (StopBits::One, "unsupported stop bits one"),
            (
                StopBits::OneAndAHalf,
                "unsupported stop bits one and a half",
            ),
            (StopBits::Two, "unsupported stop bits two"),
        ] {
            assert_eq!(
                Ch34xError::UnsupportedStopBits { stop_bits }.to_string(),
                message
            );
        }
        assert_eq!(
            StatusError::InterruptTooShort {
                received_length_bytes: 3
            }
            .to_string(),
            "an interrupt status of 3 bytes, not 4"
        );
        assert_eq!(
            StatusError::RegistersTooShort {
                received_length_bytes: 1
            }
            .to_string(),
            "a status register reply of 1 bytes, not 2"
        );
    }
}

#[cfg(kani)]
mod verification {
    use super::{
        Ch34xError, LineSettings, OSCILLATOR_HERTZ, Serial, Status, StopBits, divisor, find,
        line_control_value,
    };
    use crate::vendor_serial::{ControlLines, Parity};

    /// Falsification: replayable `falsifications/vendor_serial.ch34x.verification.the_baud_divisor_is_total_and_reaches_the_published_rates.patch`
    /// **The baud divisor is total and reaches the published rates**: for every rate, the
    /// arithmetic never panics, refuses only the rates outside the chip's range, and every answer
    /// holds a prescaler from the datasheet's eight and a divisor from 2 to 256. Each published
    /// rate is reached within the vendor's 0.2 percent, and the register pair carries the
    /// complement of the prescaler and 256 minus the divisor.
    #[kani::proof]
    fn the_baud_divisor_is_total_and_reaches_the_published_rates() {
        let bits_per_second: u32 = kani::any();
        if let Ok(divisor) = divisor(bits_per_second) {
            assert!((46..=3_000_000).contains(&bits_per_second));
            assert!(matches!(
                divisor.prescaler(),
                1 | 2 | 8 | 16 | 64 | 128 | 512 | 1024
            ));
            assert!((2..=256).contains(&divisor.divisor()));
            assert!(
                divisor.prescaler_register() & 0x80 == 0x80,
                "the buffering bit is set"
            );
            assert!(
                divisor.divisor_register() == (256 - divisor.divisor()) as u8,
                "the complement of the divisor"
            );
            assert!(
                divisor.bits_per_second()
                    == OSCILLATOR_HERTZ
                        / (u32::from(divisor.prescaler()) * u32::from(divisor.divisor())),
                "the oscillator divided by both"
            );
        } else {
            assert!(!(46..=3_000_000).contains(&bits_per_second));
        }
        for (rate, prescaler, divisor_value) in [
            (9600u32, 8u16, 156u16),
            (115_200, 1, 104),
            (921_600, 1, 13),
            (3_000_000, 2, 2),
        ] {
            let answer = divisor(rate).unwrap();
            assert!(
                (answer.prescaler(), answer.divisor()) == (prescaler, divisor_value),
                "the datasheet's table"
            );
        }
        kani::cover!(divisor(9600).is_ok());
    }

    /// Falsification: replayable `falsifications/vendor_serial.ch34x.verification.the_line_control_and_requests_are_laid_out_as_the_part_takes_them.patch`
    /// **The line control and requests are laid out as the part takes them**: for every settings
    /// value with one or two stop bits, the receiver and transmitter are enabled, the data bits are
    /// in bits 1:0, and the parity and stop bits occupy their own bits. 1.5 stop bits are refused.
    /// Every request writes its register numbers in `wValue` and its values in `wIndex`.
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
        let two_stop_bits: bool = kani::any();
        let stop_bits = if two_stop_bits {
            StopBits::Two
        } else {
            StopBits::One
        };
        let settings = LineSettings::new(data_bits, parity, stop_bits).unwrap();
        let value = line_control_value(&settings).unwrap();
        assert!(value & super::DATA_BITS_MASK == data_bits - 5);
        assert!(value & super::RECEIVE_ENABLE_MASK != 0);
        assert!(value & super::TRANSMIT_ENABLE_MASK != 0);
        assert!((value & super::TWO_STOP_BITS_MASK != 0) == two_stop_bits);
        let one_and_a_half = LineSettings::new(data_bits, parity, StopBits::OneAndAHalf).unwrap();
        assert!(
            line_control_value(&one_and_a_half)
                == Err(Ch34xError::UnsupportedStopBits {
                    stop_bits: StopBits::OneAndAHalf
                })
        );
        let serial = Serial {
            configuration: 1,
            interface: 0,
            bulk_in_endpoint: 0x82,
            bulk_in_maximum_packet_size_bytes: 32,
            bulk_out_endpoint: 0x02,
            bulk_out_maximum_packet_size_bytes: 32,
        };
        let packet = serial.set_line_control(&settings).unwrap();
        assert!(packet.value == 0x2518);
        assert!(packet.index == u16::from(value));
        let baud = serial.set_baud_rate(115_200).unwrap();
        assert!(baud.value == 0x1312);
        assert!(baud.index == 0x9887);
        let pair = serial.write_register_pair(0x12, 0x86, 0x13, 0x64);
        assert!(pair.value == 0x1312 && pair.index == 0x6486);
        let data_terminal_ready: bool = kani::any();
        let request_to_send: bool = kani::any();
        let lines = serial.set_control_lines(ControlLines {
            data_terminal_ready,
            request_to_send,
        });
        let expected = !((if data_terminal_ready { 0x20u16 } else { 0 })
            | (if request_to_send { 0x40 } else { 0 }));
        assert!(lines.value == expected);
        assert!(serial.read_status_registers().value == 0x0706);
        kani::cover!(value == 0xc3);
    }

    /// Falsification: replayable `falsifications/vendor_serial.ch34x.verification.the_status_reader_is_total_and_inverts_the_lines.patch`
    /// **The status reader is total and inverts the lines**: for every packet of up to eight bytes,
    /// the interrupt reader accepts four bytes or more, inverts byte 2's low nibble into the four
    /// lines, and reads the multiple-change bit from byte 1; the register reader accepts two bytes
    /// or more and inverts the first. Each line reads its own bit and no other.
    #[kani::proof]
    fn the_status_reader_is_total_and_inverts_the_lines() {
        let bytes: [u8; 8] = kani::any();
        let len: usize = kani::any();
        kani::assume(len <= bytes.len());
        if let Ok(status) = Status::parse_interrupt(&bytes[..len]) {
            assert!(len >= 4);
            assert!(status.line_bits() == !bytes[2] & 0x0f);
            assert!(status.has_multiple_changes() == (bytes[1] & 0x04 != 0));
            assert!(status.has_clear_to_send() == (!bytes[2] & 0x01 != 0));
            assert!(status.has_data_set_ready() == (!bytes[2] & 0x02 != 0));
            assert!(status.has_ring_indicator() == (!bytes[2] & 0x04 != 0));
            assert!(status.has_carrier_detect() == (!bytes[2] & 0x08 != 0));
        } else {
            assert!(len < 4);
        }
        if let Ok(status) = Status::parse_registers(&bytes[..len]) {
            assert!(len >= 2);
            assert!(status.line_bits() == !bytes[0] & 0x0f);
            assert!(!status.has_multiple_changes());
        } else {
            assert!(len < 2);
        }
        kani::cover!(len >= 4);
    }

    /// Falsification: replayable `falsifications/vendor_serial.ch34x.verification.the_match_is_total_and_accepts_only_a_bulk_pair.patch`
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
        let found = find(0x1a86, 0x7523, &bytes[..len]);
        match &found {
            Ok(serial) => {
                assert!(serial.interface() == bytes[11]);
                assert!(serial.bulk_in_endpoint() & 0x80 != 0);
                assert!(serial.bulk_in_endpoint() & 0x0f != 0);
                assert!(serial.bulk_out_endpoint() & 0x80 == 0);
                assert!(serial.bulk_out_endpoint() & 0x0f != 0);
                assert!(
                    serial.bulk_in_maximum_packet_size_bytes() != 0
                        && serial.bulk_out_maximum_packet_size_bytes() != 0
                );
            }
            Err(refusal) => assert!(matches!(
                refusal,
                Ch34xError::Descriptor(_) | Ch34xError::NoSerialInterface
            )),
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
}
