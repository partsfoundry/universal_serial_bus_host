use crate::descriptor::DescriptorError;

/// **Why no serial port on the abstract control model was found.** Each names the fact a person
/// at the bench needs.
///
/// A later release may add a refusal, or a field to one, so a `match` on it ends in a wildcard
/// arm and a pattern on a variant's fields ends in `..`.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum AbstractControlModelError {
    /// The configuration itself was refused, before the two interfaces were found.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Descriptor(DescriptorError),
    /// The configuration has no interface of class 2, subclass 2 and a serial protocol (0 to 6) at
    /// alternate setting 0. The device is no serial port, is another kind of communications
    /// device (Ethernet, a network control model), or speaks a vendor's protocol, as a network
    /// device on RNDIS does.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    NoAbstractControlModel,
    /// A communications interface without the header, the abstract control management or the
    /// union functional descriptor, or with a union that does not name it as the controlling
    /// interface.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    NoFunctionalDescriptor {
        /// The communications interface.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        interface: u8,
    },
    /// A communications interface without an interrupt `IN` endpoint, numbered above 0 with
    /// packets of at least one byte, for its notifications.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    NoNotificationEndpoint {
        /// The communications interface.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        interface: u8,
    },
    /// No interface of class 10 at alternate setting 0, with the number the union names, follows
    /// the communications interface.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    NoDataInterface {
        /// The data interface the union named.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        interface: u8,
    },
    /// A data interface that lacks a bulk `IN` endpoint, a bulk `OUT` endpoint, or both, numbered
    /// above 0 with packets of at least one byte.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    NoBulkEndpoint {
        /// The data interface.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        interface: u8,
    },
}

impl From<DescriptorError> for AbstractControlModelError {
    /// The configuration's own refusal, as [`AbstractControlModelError::Descriptor`].
    fn from(refusal: DescriptorError) -> AbstractControlModelError {
        AbstractControlModelError::Descriptor(refusal)
    }
}

/// One line in lower case with no closing period, naming the field a variant carries. A refused
/// configuration prints as its [`DescriptorError`] does.
impl core::fmt::Display for AbstractControlModelError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Descriptor(refusal) => refusal.fmt(f),
            Self::NoAbstractControlModel => {
                f.write_str("no abstract control model interface in the configuration")
            }
            Self::NoFunctionalDescriptor { interface } => write!(
                f,
                "communications interface {interface} lacks a header, abstract control management or union functional descriptor"
            ),
            Self::NoNotificationEndpoint { interface } => write!(
                f,
                "communications interface {interface} lacks an interrupt in endpoint"
            ),
            Self::NoDataInterface { interface } => {
                write!(f, "data interface {interface} does not follow its union")
            }
            Self::NoBulkEndpoint { interface } => write!(
                f,
                "data interface {interface} lacks a bulk in or a bulk out endpoint"
            ),
        }
    }
}

/// A refused configuration prints as its own refusal, so `source` is `None` for every variant
/// and the message is not printed twice.
impl core::error::Error for AbstractControlModelError {}

/// **Why seven bytes are not a line coding.** Each names the byte that broke the rule.
///
/// A later release may add a refusal, so a `match` on it ends in a wildcard arm.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum LineCodingError {
    /// Not seven bytes.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    WrongLength {
        /// How many bytes there were.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        received_length_bytes: usize,
    },
    /// `bCharFormat` above 2.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    UndefinedStopBits {
        /// The code.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        code: u8,
    },
    /// `bParityType` above 4.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    UndefinedParity {
        /// The code.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        code: u8,
    },
    /// `bDataBits` other than 5, 6, 7, 8 or 16.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    UndefinedDataBits {
        /// The count.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        data_bits: u8,
    },
}

/// One line in lower case with no closing period, naming the value that broke the rule.
impl core::fmt::Display for LineCodingError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::WrongLength {
                received_length_bytes,
            } => {
                write!(f, "a line coding of {received_length_bytes} bytes, not 7")
            }
            Self::UndefinedStopBits { code } => write!(f, "undefined stop bits code {code}"),
            Self::UndefinedParity { code } => write!(f, "undefined parity code {code}"),
            Self::UndefinedDataBits { data_bits } => {
                write!(f, "undefined data bits {data_bits}")
            }
        }
    }
}

impl core::error::Error for LineCodingError {}

/// **Why a notification is not a `SERIAL_STATE`.** Each names the field that broke the rule.
///
/// A later release may add a refusal, so a `match` on it ends in a wildcard arm.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum SerialStateError {
    /// Not ten bytes.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    WrongLength {
        /// How many bytes there were.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        received_length_bytes: usize,
    },
    /// A header other than a class notification from an interface, with `bNotification` 0x20,
    /// `wValue` 0 and `wLength` 2. Another notification (`NETWORK_CONNECTION`,
    /// `RESPONSE_AVAILABLE`) is not refused as broken: it is not this one.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    NotSerialState,
    /// A bit of the state above bit 6 is set, where PSTN 1.2 section 6.5 reserves them.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    ReservedBits {
        /// The state as sent.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        state: u16,
    },
}

/// One line in lower case with no closing period, naming the value that broke the rule.
impl core::fmt::Display for SerialStateError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::WrongLength {
                received_length_bytes,
            } => {
                write!(
                    f,
                    "a serial state notification of {received_length_bytes} bytes, not 10"
                )
            }
            Self::NotSerialState => f.write_str("not a serial state notification"),
            Self::ReservedBits { state } => {
                write!(f, "serial state {state:#06x} sets a reserved bit")
            }
        }
    }
}

impl core::error::Error for SerialStateError {}
