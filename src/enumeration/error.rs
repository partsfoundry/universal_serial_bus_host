use crate::descriptor::DescriptorError;

// The items the documentation below links to.
#[cfg(doc)]
use super::Enumeration;
#[cfg(doc)]
use crate::descriptor::control_maximum_packet_size_bytes;

/// **One step of the plan**, named for what it reads or sets. An [`EnumerationError`] carries the
/// step that failed. A later release may add a step, so a `match` on it ends in a wildcard arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum EnumerationStep {
    /// `GET_DESCRIPTOR` of the device descriptor's first eight bytes, at address 0, for
    /// `bMaxPacketSize0` (USB 2.0 section 9.4.3, Table 9-8).
    ReadControlPacketSize,
    /// `SET_ADDRESS` to the plan's address, at address 0 (USB 2.0 section 9.4.6), or a host
    /// controller's own address step ([`Enumeration::note_bus_address_assigned`]).
    SetBusAddress,
    /// `GET_DESCRIPTOR` of the whole device descriptor, at the new address.
    ReadDeviceDescriptor,
    /// `GET_DESCRIPTOR` of the chosen configuration index's nine-byte header, for `wTotalLength`.
    ReadConfigurationHeader,
    /// `GET_DESCRIPTOR` of the chosen configuration index, all `wTotalLength` bytes.
    ReadConfiguration,
    /// `GET_DESCRIPTOR` of string descriptor 0, the languages the device offers (USB 2.0 Table
    /// 9-15).
    ReadLanguages,
    /// `GET_DESCRIPTOR` of the string `iManufacturer` names, in the first language.
    ReadManufacturerString,
    /// `GET_DESCRIPTOR` of the string `iProduct` names, in the first language.
    ReadProductString,
    /// `GET_DESCRIPTOR` of the string `iSerialNumber` names, in the first language.
    ReadSerialNumberString,
}

/// What the step was doing, in lower case with no closing period, so a refusal reads as
/// "while reading the device descriptor: ...".
impl core::fmt::Display for EnumerationStep {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::ReadControlPacketSize => "reading the first eight bytes of the device descriptor",
            Self::SetBusAddress => "setting the address",
            Self::ReadDeviceDescriptor => "reading the device descriptor",
            Self::ReadConfigurationHeader => "reading the configuration header",
            Self::ReadConfiguration => "reading the configuration",
            Self::ReadLanguages => "reading the language list",
            Self::ReadManufacturerString => "reading the manufacturer string",
            Self::ReadProductString => "reading the product string",
            Self::ReadSerialNumberString => "reading the serial number string",
        })
    }
}

/// **What was wrong with a reply.** A later release may add a kind, or a field to one, so a
/// `match` on it ends in a wildcard arm and a pattern on a variant's fields ends in `..`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum EnumerationErrorKind {
    /// The reply is not the descriptor the step asked for, or is cut short.
    Descriptor(DescriptorError),
    /// `bMaxPacketSize0` is not a size the device's speed allows
    /// ([`control_maximum_packet_size_bytes`]), so the host controller cannot be told a packet size
    /// for the control endpoint.
    #[non_exhaustive]
    ControlPacketSizeNotAllowed {
        /// (`control_packet_size_code`, `bMaxPacketSize0` at byte 7 of USB 2.0 Table 9-8): the
        /// code the device sent, a size or an exponent by speed and so carrying no unit.
        #[doc(alias = "bMaxPacketSize0")]
        control_packet_size_code: u8,
    },
    /// The whole device descriptor's `bMaxPacketSize0` differs from the one in its first eight
    /// bytes, on which every transfer since was sized.
    #[non_exhaustive]
    ControlPacketSizeChanged {
        /// `bMaxPacketSize0` in the first eight bytes.
        first_read_code: u8,
        /// `bMaxPacketSize0` in the whole device descriptor.
        whole_read_code: u8,
    },
    /// The device descriptor's `bNumConfigurations` is zero, so there is no configuration to read.
    NoConfiguration,
    /// The plan asked for a configuration index the device descriptor does not count, so the
    /// device would answer no descriptor at that index.
    #[non_exhaustive]
    NoSuchConfiguration {
        /// The index the plan asked for, which [`Enumeration::with_configuration`] chose.
        configuration_index: u8,
        /// `bNumConfigurations`: how many configurations the device offers.
        configurations: u8,
    },
}

/// One line in lower case with no closing period. A refused descriptor prints as its
/// [`DescriptorError`] does.
impl core::fmt::Display for EnumerationErrorKind {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Descriptor(refusal) => refusal.fmt(f),
            Self::ControlPacketSizeNotAllowed {
                control_packet_size_code,
            } => write!(
                f,
                "control packet size code {control_packet_size_code} is not allowed at the \
                 device's speed"
            ),
            Self::ControlPacketSizeChanged {
                first_read_code,
                whole_read_code,
            } => write!(
                f,
                "control packet size code changed from {first_read_code} to {whole_read_code}"
            ),
            Self::NoConfiguration => f.write_str("the device offers no configuration"),
            Self::NoSuchConfiguration {
                configuration_index,
                configurations,
            } => write!(
                f,
                "configuration index {configuration_index} is not one of the {configurations} the \
                 device offers"
            ),
        }
    }
}

/// **Why enumeration stopped**: the step that failed, and what was wrong with its reply.
/// A later release may add a field, so a pattern on it ends in `..`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct EnumerationError {
    /// The step whose reply was refused.
    pub step: EnumerationStep,
    /// What was wrong with it.
    pub kind: EnumerationErrorKind,
}

/// "while" and the step, then the kind, in one lower-case line with no closing period.
impl core::fmt::Display for EnumerationError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "while {}: {}", self.step, self.kind)
    }
}

/// The refusal prints its kind, so `source` is `None` and the message is not printed twice.
impl core::error::Error for EnumerationError {}
