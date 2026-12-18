//! **Ethernet over the communications device class** (USB Class Definitions for Communications
//! Devices 1.2, called CDC 1.2 below; the USB Communications Class Subclass Specification for
//! Ethernet Control Model Devices 1.2, called ECM 1.2; and the USB Communications Class Subclass
//! Specification for Network Control Model Devices 1.0, called NCM 1.0).
//!
//! An Ethernet adapter, a phone sharing its connection or a single-board computer in gadget mode
//! presents one of two communications subclasses: the Ethernet control model (ECM 1.2), which
//! carries one Ethernet frame per bulk transfer, or the network control model (NCM 1.0), which
//! packs several frames into a transfer block. Each offers a communications interface, of class 2
//! and subclass 6 (ECM) or 13 (NCM), and a data interface of class 10. The communications interface
//! takes the class requests and sends notifications on an interrupt `IN` endpoint. The data
//! interface's alternate setting carries Ethernet frames on a bulk `IN` and a bulk `OUT` endpoint.
//!
//! - [`find_ethernet_device`](crate::ethernet_device::find_ethernet_device) matches the two interfaces on the chapter 9 [`ConfigurationWalk`](crate::descriptor::ConfigurationWalk),
//!   reading the header, union, Ethernet networking and NCM functional descriptors, the media
//!   access control (MAC) address string index, and the alternate setting of the data interface
//!   that holds both bulk endpoints.
//! - [`EthernetNetworkingDescriptor::parse`](crate::ethernet_device::EthernetNetworkingDescriptor::parse) and [`NetworkControlModelDescriptor::parse`](crate::ethernet_device::NetworkControlModelDescriptor::parse) read
//!   every field of the two functional descriptors, including the statistics the device collects,
//!   its multicast and power management filter counts, and the NCM release and capabilities.
//! - [`set_ethernet_packet_filter`](crate::ethernet_device::set_ethernet_packet_filter) builds the class request of ECM 1.2 section 6.2 that tells the
//!   device which frames to accept, [`set_packet_filter`](crate::ethernet_device::set_packet_filter) builds the same request from a typed
//!   [`PacketFilter`](crate::ethernet_device::PacketFilter), and [`get_ethernet_statistic`](crate::ethernet_device::get_ethernet_statistic) asks for one of its counters.
//!   The request constants of both subclasses are here, with builders where the value fits the
//!   setup packet: the NCM network address, transfer block format, input size, maximum datagram
//!   size and cyclic redundancy check (CRC) mode requests.
//! - [`get_transfer_block_parameters`](crate::ethernet_device::get_transfer_block_parameters) builds NCM's `GET_NTB_PARAMETERS` request, and
//!   [`TransferBlockParameters::parse`](crate::ethernet_device::TransferBlockParameters::parse) reads the reply: the block sizes the device takes and the
//!   [`BlockLayout`](crate::ethernet_device::transfer_block_16_bit::BlockLayout) it asks of blocks the host sends.
//! - [`NetworkConnection::parse`](crate::ethernet_device::NetworkConnection::parse) and [`ConnectionSpeedChange::parse`](crate::ethernet_device::ConnectionSpeedChange::parse) read the two notifications
//!   of ECM 1.2 section 6.3, [`Notification::parse`](crate::ethernet_device::Notification::parse) reads either, and [`notifications`](crate::ethernet_device::notifications) reads
//!   each notification of a transfer that holds several.
//! - [`transfer_block_16_bit`](crate::ethernet_device::transfer_block_16_bit) reads and builds the 16-bit transfer blocks of NCM 1.0 section 3, which
//!   carry the frames themselves.
//!
//! The frames on the data interface and the transfers themselves are the caller's. The class
//! requests are named and built here, but none is sent and no device has confirmed the transfer
//! behavior.

/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "NTB16")]
pub mod transfer_block_16_bit;

mod descriptors;
mod networking;
mod requests;

pub use descriptors::{EthernetNetworkingDescriptor, NetworkControlModelDescriptor};
pub use networking::{
    EthernetLink, PacketFilter, PacketFilterError, PacketType, StationMacAddress,
    StationMacAddressError,
};
pub use requests::*;

use crate::communications_device::{
    CLASS_COMMUNICATIONS, CLASS_DATA, CLASS_SPECIFIC_INTERFACE_DESCRIPTOR_TYPE,
};
use crate::descriptor::{
    ConfigurationWalk, DescriptorError, EndpointDescriptor, InterfaceDescriptor, TransferType,
    WalkedDescriptor,
};
use crate::request::Direction;
use transfer_block_16_bit::{BlockLayout, TransferBlock16BitBuildError};

/// The Ethernet networking control model subclass (ECM 1.2 section 3.3, table 4).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "ECM")]
pub const SUBCLASS_ETHERNET_NETWORKING_CONTROL_MODEL: u8 = 0x06;
/// The network control model subclass (NCM 1.0 section 4.2, table 4).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "NCM")]
pub const SUBCLASS_NETWORK_CONTROL_MODEL: u8 = 0x0d;
/// The protocol code of a control interface that runs no encapsulated command protocol (NCM 1.0
/// section 4.2). ECM 1.2 defines no protocol code for its interface and reports the same 0.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const PROTOCOL_NONE: u8 = 0x00;

/// `bDescriptorSubtype` of the header functional descriptor (CDC 1.2 section 5.2.3), which opens
/// the functional descriptors.
const HEADER: u8 = 0x00;
/// `bDescriptorSubtype` of the union functional descriptor.
const UNION: u8 = 0x06;
/// `bDescriptorSubtype` of the Ethernet networking functional descriptor (ECM 1.2 section 5.4).
const ETHERNET_NETWORKING: u8 = 0x0f;
/// `bDescriptorSubtype` of the NCM functional descriptor (NCM 1.0 section 6.2.1).
const NCM: u8 = 0x1a;

/// How many bytes the Ethernet networking functional descriptor holds (ECM 1.2 section 5.4,
/// table 3).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const ETHERNET_NETWORKING_DESCRIPTOR_BYTES: usize = 13;
/// How many bytes the NCM functional descriptor holds (NCM 1.0 section 6.2.1, table 6-2).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const NETWORK_CONTROL_MODEL_DESCRIPTOR_BYTES: usize = 6;

/// The class request `SET_ETHERNET_MULTICAST_FILTERS` (ECM 1.2 section 6.2.1, table 6): `N`
/// 48-bit multicast addresses follow the setup packet.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const SET_ETHERNET_MULTICAST_FILTERS: u8 = 0x40;
/// The class request `SET_ETHERNET_POWER_MANAGEMENT_PATTERN_FILTER` (ECM 1.2 section 6.2.2).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const SET_ETHERNET_POWER_MANAGEMENT_PATTERN_FILTER: u8 = 0x41;
/// The class request `GET_ETHERNET_POWER_MANAGEMENT_PATTERN_FILTER` (ECM 1.2 section 6.2.3).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const GET_ETHERNET_POWER_MANAGEMENT_PATTERN_FILTER: u8 = 0x42;
/// The class request `SET_ETHERNET_PACKET_FILTER` (ECM 1.2 section 6.2.4, table 6), whose
/// `wValue` is a [`PACKET_TYPE_`](PACKET_TYPE_PROMISCUOUS) bitmap.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const SET_ETHERNET_PACKET_FILTER: u8 = 0x43;
/// The class request `GET_ETHERNET_STATISTIC` (ECM 1.2 section 6.2.5, table 6), whose `wValue` is
/// one of the [`ETHERNET_STATISTIC_`](ETHERNET_STATISTIC_TRANSMIT_OK) selectors and whose reply is
/// the four bytes of a 32-bit counter.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const GET_ETHERNET_STATISTIC: u8 = 0x44;

/// The class request `GET_NTB_PARAMETERS` (NCM 1.0 section 7.2.1), whose reply is the 28 bytes
/// [`TransferBlockParameters::parse`] reads.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "GET_NTB_PARAMETERS")]
pub const GET_TRANSFER_BLOCK_PARAMETERS: u8 = 0x80;
/// The class request `GET_NET_ADDRESS` (NCM 1.0 section 7.2.2): the six bytes of the function's
/// current 48-bit station address.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "GET_NET_ADDRESS")]
pub const GET_NETWORK_ADDRESS: u8 = 0x81;
/// The class request `SET_NET_ADDRESS` (NCM 1.0 section 7.2.3): six bytes of a new 48-bit station
/// address follow the setup packet.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "SET_NET_ADDRESS")]
pub const SET_NETWORK_ADDRESS: u8 = 0x82;
/// The class request `GET_NTB_FORMAT` (NCM 1.0 section 7.2.4): two bytes, the transfer block
/// format in use.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "GET_NTB_FORMAT")]
pub const GET_TRANSFER_BLOCK_FORMAT: u8 = 0x83;
/// The class request `SET_NTB_FORMAT` (NCM 1.0 section 7.2.5), whose `wValue` is one of the
/// [`TRANSFER_BLOCK_FORMAT_`](TRANSFER_BLOCK_FORMAT_16_BIT) codes.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "SET_NTB_FORMAT")]
pub const SET_TRANSFER_BLOCK_FORMAT: u8 = 0x84;
/// The class request `GET_NTB_INPUT_SIZE` (NCM 1.0 section 7.2.6): the transfer block input size
/// structure.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "GET_NTB_INPUT_SIZE")]
pub const GET_TRANSFER_BLOCK_INPUT_SIZE: u8 = 0x85;
/// The class request `SET_NTB_INPUT_SIZE` (NCM 1.0 section 7.2.7): four or eight bytes of the
/// transfer block input size structure follow the setup packet.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "SET_NTB_INPUT_SIZE")]
pub const SET_TRANSFER_BLOCK_INPUT_SIZE: u8 = 0x86;
/// The class request `GET_MAX_DATAGRAM_SIZE` (NCM 1.0 section 7.2.8): two bytes, the current
/// maximum datagram size.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "GET_MAX_DATAGRAM_SIZE")]
pub const GET_MAXIMUM_DATAGRAM_SIZE: u8 = 0x87;
/// The class request `SET_MAX_DATAGRAM_SIZE` (NCM 1.0 section 7.2.9): two bytes of the new
/// maximum datagram size follow the setup packet.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "SET_MAX_DATAGRAM_SIZE")]
pub const SET_MAXIMUM_DATAGRAM_SIZE: u8 = 0x88;
/// The class request `GET_CRC_MODE` (NCM 1.0 section 7.2.10): two bytes, `0` when the function
/// appends no CRC and `1` when it appends one.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const GET_CRC_MODE: u8 = 0x89;
/// The class request `SET_CRC_MODE` (NCM 1.0 section 7.2.11), whose `wValue` is `0` or `1`.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const SET_CRC_MODE: u8 = 0x8a;

/// How many bytes the `GET_NTB_PARAMETERS` reply holds (NCM 1.0 section 7.2.1, table 7-3).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "NTB_PARAMETERS")]
pub const TRANSFER_BLOCK_PARAMETERS_BYTES: usize = 28;
/// How many bytes the full transfer block input size structure holds (NCM 1.0 section 7.2.7,
/// table 7-4).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "NTB_INPUT_SIZE")]
pub const TRANSFER_BLOCK_INPUT_SIZE_BYTES: usize = 8;

/// Transfer block format `NTB-16`, the format every NCM function supports (NCM 1.0 section
/// 7.2.5).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "NTB-16")]
pub const TRANSFER_BLOCK_FORMAT_16_BIT: u16 = 0x0000;
/// Transfer block format `NTB-32` (NCM 1.0 section 7.2.5).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "NTB-32")]
pub const TRANSFER_BLOCK_FORMAT_32_BIT: u16 = 0x0001;

/// Bit 0 of a packet filter (ECM 1.2 table 12): every frame.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const PACKET_TYPE_PROMISCUOUS: u16 = 0x0001;
/// Bit 1 of a packet filter: every multicast frame, without the filter's list.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const PACKET_TYPE_ALL_MULTICAST: u16 = 0x0002;
/// Bit 2 of a packet filter: the frames addressed to the device's MAC address.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const PACKET_TYPE_DIRECTED: u16 = 0x0004;
/// Bit 3 of a packet filter: the broadcast frames.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const PACKET_TYPE_BROADCAST: u16 = 0x0008;
/// Bit 4 of a packet filter: the multicast frames the device's list names.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const PACKET_TYPE_MULTICAST: u16 = 0x0010;

/// The notification `NETWORK_CONNECTION` (ECM 1.2 section 6.3.1): the network is connected or
/// disconnected.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const NETWORK_CONNECTION: u8 = 0x00;
/// The notification `CONNECTION_SPEED_CHANGE` (ECM 1.2 section 6.3.2): the link's two rates
/// changed.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const CONNECTION_SPEED_CHANGE: u8 = 0x2a;

/// How many bytes a notification's header holds: the eight bytes laid out as a setup packet's
/// (CDC 1.2 section 6.3), of which the last two count the bytes after it.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const NOTIFICATION_HEADER_BYTES: usize = 8;
/// How many bytes a `NETWORK_CONNECTION` notification holds: a header and no data (ECM 1.2
/// section 6.3.1).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const NETWORK_CONNECTION_NOTIFICATION_BYTES: usize = 8;
/// How many bytes a `CONNECTION_SPEED_CHANGE` notification holds: a header and the two rates
/// (ECM 1.2 section 6.3.2).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const CONNECTION_SPEED_CHANGE_NOTIFICATION_BYTES: usize = 16;

/// **Which model an Ethernet function speaks.** A later release may read another, so a `match` on
/// it ends in a wildcard arm.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum EthernetModel {
    /// The Ethernet control model of ECM 1.2: one frame per bulk transfer.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "ECM")]
    EthernetControlModel,
    /// The network control model of NCM 1.0: frames in a 16-bit transfer block.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "NCM")]
    NetworkControlModel,
}

/// **Why no Ethernet function was found.** Each names the fact a person at the bench needs.
///
/// A later release may add a refusal, or a field to one, so a `match` on it ends in a wildcard
/// arm and a pattern on a variant's fields ends in `..`.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum EthernetDeviceError {
    /// The configuration itself was refused, before the two interfaces were found.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Descriptor(DescriptorError),
    /// The configuration has no communications interface of subclass 6 or 13, protocol 0, at
    /// alternate setting 0.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    NoEthernetFunction,
    /// A communications interface without the header, union and Ethernet networking functional
    /// descriptors, or an NCM interface without its NCM functional descriptor. An interface whose
    /// union does not name it as the controlling interface is refused the same way.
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
    /// No interface of class 10 with the number the union names follows the communications
    /// interface.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    NoDataInterface {
        /// The data interface the union named.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        interface: u8,
    },
    /// A data interface whose alternate settings hold no bulk `IN` and bulk `OUT` endpoint pair,
    /// each numbered above 0 with packets of at least one byte.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    NoBulkEndpoint {
        /// The data interface.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        interface: u8,
    },
}

impl From<DescriptorError> for EthernetDeviceError {
    /// The configuration's own refusal, as [`EthernetDeviceError::Descriptor`].
    fn from(refusal: DescriptorError) -> EthernetDeviceError {
        EthernetDeviceError::Descriptor(refusal)
    }
}

/// One line in lower case with no closing period, naming the field a variant carries. A refused
/// configuration prints as its [`DescriptorError`] does.
impl core::fmt::Display for EthernetDeviceError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Descriptor(refusal) => refusal.fmt(f),
            Self::NoEthernetFunction => {
                f.write_str("no Ethernet control model or network control model interface")
            }
            Self::NoFunctionalDescriptor { interface } => write!(
                f,
                "communications interface {interface} lacks a header, union, Ethernet networking or NCM functional descriptor"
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
                "data interface {interface} has no alternate setting with a bulk in and a bulk out endpoint"
            ),
        }
    }
}

impl core::error::Error for EthernetDeviceError {}

/// **An Ethernet function: its two interfaces and three endpoints.** Only
/// [`find_ethernet_device`] builds one, so every value describes interfaces a device sent, and its
/// fields are private, each read through a method named for it.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct EthernetDevice {
    /// The `bConfigurationValue` to select with `SET_CONFIGURATION`.
    configuration: u8,
    /// The model the communications interface speaks.
    model: EthernetModel,
    /// The communications interface's number, for the class requests.
    control_interface: u8,
    /// `iMACAddress` of the Ethernet networking functional descriptor: the string index of the
    /// device's 48-bit MAC address, or 0 when the device names none.
    mac_address_string_index: u8,
    /// (`maximum_segment_size_bytes`, `wMaxSegmentSize` in ECM 1.2 section 5.3): the largest frame
    /// the data interface carries, in bytes.
    #[doc(alias = "wMaxSegmentSize")]
    maximum_segment_size_bytes: u16,
    /// `bcdNcmVersion` of the NCM functional descriptor, and `None` for ECM.
    network_control_model_release_binary_coded_decimal: Option<u16>,
    /// `bmNetworkCapabilities` of the NCM functional descriptor, and `None` for ECM.
    network_capabilities: Option<u8>,
    /// The notification endpoint's number and direction (`0x82` for endpoint 2 `IN`), with the
    /// reserved bits 6:4 of `bEndpointAddress` cleared.
    notification_endpoint: u8,
    /// The notification endpoint's packet size in bytes (`wMaxPacketSize` bits 10:0), at least 1.
    notification_maximum_packet_size_bytes: u16,
    /// The notification endpoint's `bInterval`, as the device sent it.
    notification_interval: u8,
    /// The data interface's number, as the union names it.
    data_interface: u8,
    /// The alternate setting of the data interface that holds the bulk pair.
    data_alternate_setting: u8,
    /// The bulk `IN` endpoint's number and direction, with the reserved bits cleared.
    bulk_in_endpoint: u8,
    /// The bulk `IN` endpoint's packet size in bytes, at least 1.
    bulk_in_maximum_packet_size_bytes: u16,
    /// The bulk `OUT` endpoint's number and direction, with the reserved bits cleared.
    bulk_out_endpoint: u8,
    /// The bulk `OUT` endpoint's packet size in bytes, at least 1.
    bulk_out_maximum_packet_size_bytes: u16,
}

impl EthernetDevice {
    /// The `bConfigurationValue` to select with `SET_CONFIGURATION`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn configuration_value(&self) -> u8 {
        self.configuration
    }

    /// The model the communications interface speaks.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn model(&self) -> EthernetModel {
        self.model
    }

    /// The communications interface's number, for the class requests.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn control_interface(&self) -> u8 {
        self.control_interface
    }

    /// `iMACAddress` of the Ethernet networking functional descriptor: the string index of the
    /// device's MAC address, or 0 when the device names none.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "iMACAddress")]
    #[must_use]
    pub const fn mac_address_string_index(&self) -> u8 {
        self.mac_address_string_index
    }

    /// (`maximum_segment_size_bytes`, `wMaxSegmentSize` in ECM 1.2 section 5.3): the largest frame
    /// the data interface carries, in bytes.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "wMaxSegmentSize")]
    #[must_use]
    pub const fn maximum_segment_size_bytes(&self) -> u16 {
        self.maximum_segment_size_bytes
    }

    /// `bcdNcmVersion` of the NCM functional descriptor, and `None` for ECM.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "bcdNcmVersion")]
    #[must_use]
    pub const fn network_control_model_release_binary_coded_decimal(&self) -> Option<u16> {
        self.network_control_model_release_binary_coded_decimal
    }

    /// `bmNetworkCapabilities` of the NCM functional descriptor, and `None` for ECM.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "bmNetworkCapabilities")]
    #[must_use]
    pub const fn network_capabilities(&self) -> Option<u8> {
        self.network_capabilities
    }

    /// The notification endpoint's number and direction (`0x82` for endpoint 2 `IN`), with the
    /// reserved bits 6:4 of `bEndpointAddress` cleared.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn notification_endpoint(&self) -> u8 {
        self.notification_endpoint
    }

    /// The notification endpoint's packet size in bytes (`wMaxPacketSize` bits 10:0), at least 1.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn notification_maximum_packet_size_bytes(&self) -> u16 {
        self.notification_maximum_packet_size_bytes
    }

    /// The notification endpoint's `bInterval`, as the device sent it.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn notification_interval(&self) -> u8 {
        self.notification_interval
    }

    /// The data interface's number, as the union names it.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn data_interface(&self) -> u8 {
        self.data_interface
    }

    /// The alternate setting of the data interface that holds the bulk pair, to select with
    /// `SET_INTERFACE` when it is not 0.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn data_alternate_setting(&self) -> u8 {
        self.data_alternate_setting
    }

    /// The bulk `IN` endpoint's number and direction, with the reserved bits cleared.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn bulk_in_endpoint(&self) -> u8 {
        self.bulk_in_endpoint
    }

    /// The bulk `IN` endpoint's packet size in bytes, at least 1.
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

    /// The bulk `OUT` endpoint's packet size in bytes, at least 1.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn bulk_out_maximum_packet_size_bytes(&self) -> u16 {
        self.bulk_out_maximum_packet_size_bytes
    }
}

/// Whether `interface` is a communications interface of one of the two Ethernet models, with no
/// protocol, at alternate setting 0.
fn is_ethernet_control(interface: &InterfaceDescriptor) -> bool {
    interface.alternate_setting() == 0
        && interface.class() == CLASS_COMMUNICATIONS
        && matches!(
            interface.subclass(),
            SUBCLASS_ETHERNET_NETWORKING_CONTROL_MODEL | SUBCLASS_NETWORK_CONTROL_MODEL
        )
        && interface.protocol() == PROTOCOL_NONE
}

/// Whether `endpoint` can carry what it is for: a transfer of `transfer_type` in `direction`,
/// numbered above 0, with packets of at least one byte.
fn is_usable(
    endpoint: &EndpointDescriptor,
    transfer_type: TransferType,
    direction: Direction,
) -> bool {
    endpoint.transfer_type() == transfer_type
        && endpoint.direction() == direction
        && endpoint.number() != 0
        && endpoint.maximum_packet_size_bytes() != 0
}

/// The communications interface the walk is inside, and what it has shown so far.
#[derive(Clone, Copy)]
struct Control {
    interface: InterfaceDescriptor,
    model: EthernetModel,
    header: bool,
    data_interface: Option<u8>,
    ethernet_descriptor: Option<EthernetNetworkingDescriptor>,
    network_control_model_descriptor: Option<NetworkControlModelDescriptor>,
    notification: Option<EndpointDescriptor>,
}

impl Control {
    /// A communications interface of `model` with nothing read yet.
    const fn new(interface: InterfaceDescriptor, model: EthernetModel) -> Control {
        Control {
            interface,
            model,
            header: false,
            data_interface: None,
            ethernet_descriptor: None,
            network_control_model_descriptor: None,
            notification: None,
        }
    }

    /// Read one functional descriptor of the interface. The header must come first (CDC 1.2
    /// section 5.2.3), so a descriptor before it is not read, and a union names this interface as
    /// its controlling interface.
    fn read(&mut self, descriptor: &[u8]) {
        match *descriptor {
            [_, CLASS_SPECIFIC_INTERFACE_DESCRIPTOR_TYPE, HEADER, ..] if descriptor.len() >= 5 => {
                self.header = true;
            }
            [
                _,
                CLASS_SPECIFIC_INTERFACE_DESCRIPTOR_TYPE,
                UNION,
                controlling,
                subordinate,
                ..,
            ] if self.header && controlling == self.interface.number() => {
                self.data_interface.get_or_insert(subordinate);
            }
            [
                _,
                CLASS_SPECIFIC_INTERFACE_DESCRIPTOR_TYPE,
                ETHERNET_NETWORKING,
                ..,
            ] if self.header => {
                if let Ok(ethernet) = EthernetNetworkingDescriptor::parse(descriptor) {
                    self.ethernet_descriptor.get_or_insert(ethernet);
                }
            }
            [_, CLASS_SPECIFIC_INTERFACE_DESCRIPTOR_TYPE, NCM, ..] if self.header => {
                if let Ok(network_control_model) = NetworkControlModelDescriptor::parse(descriptor)
                {
                    self.network_control_model_descriptor
                        .get_or_insert(network_control_model);
                }
            }
            _ => {}
        }
    }

    /// The interface's data interface to look for, or the refusal of an incomplete interface.
    fn finish(self) -> Result<Ready, EthernetDeviceError> {
        let interface = self.interface.number();
        let (Some(data_interface), Some(ethernet)) =
            (self.data_interface, self.ethernet_descriptor)
        else {
            return Err(EthernetDeviceError::NoFunctionalDescriptor { interface });
        };
        let network_control_model = self.network_control_model_descriptor;
        if self.model == EthernetModel::NetworkControlModel && network_control_model.is_none() {
            return Err(EthernetDeviceError::NoFunctionalDescriptor { interface });
        }
        let Some(notification) = self.notification else {
            return Err(EthernetDeviceError::NoNotificationEndpoint { interface });
        };
        Ok(Ready {
            control: self.interface,
            model: self.model,
            data_interface,
            mac_address_string_index: ethernet.mac_address_string_index(),
            maximum_segment_size_bytes: ethernet.maximum_segment_size_bytes(),
            ncm_version: network_control_model.map(|ncm| ncm.release_binary_coded_decimal()),
            ncm_capabilities: network_control_model.map(|ncm| ncm.capabilities()),
            notification,
        })
    }
}

/// A complete communications interface, waiting for its data interface.
#[derive(Clone, Copy)]
struct Ready {
    control: InterfaceDescriptor,
    model: EthernetModel,
    data_interface: u8,
    mac_address_string_index: u8,
    maximum_segment_size_bytes: u16,
    ncm_version: Option<u16>,
    ncm_capabilities: Option<u8>,
    notification: EndpointDescriptor,
}

/// Where the walk is.
#[derive(Clone, Copy)]
enum State {
    /// Outside any interface the match reads.
    Outside,
    /// Inside a communications interface.
    Control(Control),
    /// Past a complete communications interface, before its data interface.
    Waiting(Ready),
    /// Inside one alternate setting of the data interface, with the bulk endpoints found so far.
    Data {
        ready: Ready,
        alternate_setting: u8,
        bulk_in: Option<EndpointDescriptor>,
        bulk_out: Option<EndpointDescriptor>,
    },
}

impl State {
    /// The state at the end of an interface the walk is inside, and that interface's refusal if
    /// it was incomplete.
    fn leave(self) -> (State, Option<EthernetDeviceError>) {
        match self {
            State::Control(control) => match control.finish() {
                Ok(ready) => (State::Waiting(ready), None),
                Err(refusal) => (State::Outside, Some(refusal)),
            },
            State::Data { ready, .. } => (
                State::Outside,
                Some(EthernetDeviceError::NoBulkEndpoint {
                    interface: ready.data_interface,
                }),
            ),
            other => (other, None),
        }
    }
}

/// The state after an interface descriptor, and any refusal the interface closed.
fn interface_state(
    state: State,
    interface: &InterfaceDescriptor,
) -> (State, Option<EthernetDeviceError>) {
    // The data interface's alternate settings follow one another, and only the pair in one of them
    // is the function's. A later alternate setting starts the search for the pair again, rather
    // than ending the interface.
    match state {
        State::Data { ready, .. }
            if interface.class() == CLASS_DATA && interface.number() == ready.data_interface =>
        {
            (
                State::Data {
                    ready,
                    alternate_setting: interface.alternate_setting(),
                    bulk_in: None,
                    bulk_out: None,
                },
                None,
            )
        }
        _ => {
            let (left, incomplete) = state.leave();
            let next = match left {
                _ if is_ethernet_control(interface) => {
                    let model = if interface.subclass() == SUBCLASS_NETWORK_CONTROL_MODEL {
                        EthernetModel::NetworkControlModel
                    } else {
                        EthernetModel::EthernetControlModel
                    };
                    State::Control(Control::new(*interface, model))
                }
                State::Waiting(ready)
                    if interface.class() == CLASS_DATA
                        && interface.number() == ready.data_interface =>
                {
                    State::Data {
                        ready,
                        alternate_setting: interface.alternate_setting(),
                        bulk_in: None,
                        bulk_out: None,
                    }
                }
                other => other,
            };
            (next, incomplete)
        }
    }
}

/// **Find an Ethernet control model or network control model function in a configuration**: the
/// first communications interface of subclass 6 or 13, protocol 0, at alternate setting 0, with
/// its header, union, Ethernet networking and (for NCM) NCM functional descriptors and an
/// interrupt `IN` endpoint, then the data interface its union names, at the alternate setting
/// whose bulk `IN` and bulk `OUT` endpoints are its own. Every endpoint is numbered above 0 with
/// packets of at least one byte, and the first of each kind is taken. An incomplete pair is passed
/// over for a later one. Other interfaces may stand between the two, but the data interface must
/// come after the communications interface, as every device seen sends them.
///
/// # Errors
///
/// [`EthernetDeviceError::Descriptor`] for what [`ConfigurationWalk`] refuses; else the refusal of
/// the last incomplete pair, or [`EthernetDeviceError::NoEthernetFunction`].
///
/// # Examples
///
/// The layout of ECM 1.2 for a Huawei E3372 in its ECM mode:
/// ```
/// use universal_serial_bus_host::ethernet_device::{EthernetDeviceError, EthernetModel, find_ethernet_device};
/// # fn main() -> Result<(), EthernetDeviceError> {
/// let configuration = [
///     9, 2, 94, 0, 3, 1, 0, 0x80, 1, // configuration 1, 94 bytes, three interfaces
///     9, 4, 0, 0, 1, 2, 6, 0, 5, // interface 0: communications, Ethernet control model
///     5, 0x24, 0, 0x10, 1, // header, CDC 1.10
///     5, 0x24, 6, 0, 1, // union: interface 0 controls interface 1
///     13, 0x24, 0x0f, 7, 0, 0, 0, 0, 0xea, 0x05, 0, 0, 0, // Ethernet, MAC 7, 1514 bytes
///     7, 5, 0x83, 3, 16, 0, 5, // endpoint 3 `IN`, interrupt, 16 bytes
///     9, 4, 1, 0, 2, 10, 6, 0, 6, // interface 1: data
///     7, 5, 0x82, 2, 0, 2, 0, // endpoint 2 `IN`, bulk, 512 bytes
///     7, 5, 0x02, 2, 0, 2, 0, // endpoint 2 `OUT`, bulk, 512 bytes
///     9, 4, 2, 0, 2, 8, 6, 0x50, 4, // interface 2: mass storage, which the match passes over
///     7, 5, 0x84, 2, 0, 2, 0, 7, 5, 0x04, 2, 0, 2, 0,
/// ];
/// let ethernet = find_ethernet_device(&configuration)?;
/// assert_eq!((ethernet.model(), ethernet.control_interface()), (EthernetModel::EthernetControlModel, 0));
/// assert_eq!((ethernet.data_interface(), ethernet.mac_address_string_index(), ethernet.maximum_segment_size_bytes(), ethernet.bulk_in_endpoint()), (1, 7, 1514, 0x82));
/// # Ok(())
/// # }
/// ```
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub fn find_ethernet_device(configuration: &[u8]) -> Result<EthernetDevice, EthernetDeviceError> {
    let walk = ConfigurationWalk::new(configuration)?;
    let header = walk.header();
    let mut state = State::Outside;
    let mut refusal = None;

    for descriptor in walk {
        match descriptor? {
            WalkedDescriptor::Interface(interface) => {
                let (next, incomplete) = interface_state(state, &interface);
                state = next;
                refusal = incomplete.or(refusal);
            }
            WalkedDescriptor::Other(bytes) => {
                if let State::Control(control) = &mut state {
                    control.read(bytes);
                }
            }
            WalkedDescriptor::Endpoint {
                endpoint_descriptor: endpoint,
                ..
            } => match &mut state {
                State::Control(control)
                    if is_usable(&endpoint, TransferType::Interrupt, Direction::DeviceToHost) =>
                {
                    control.notification.get_or_insert(endpoint);
                }
                State::Data {
                    ready,
                    alternate_setting,
                    bulk_in,
                    bulk_out,
                } => {
                    if is_usable(&endpoint, TransferType::Bulk, Direction::DeviceToHost) {
                        bulk_in.get_or_insert(endpoint);
                    } else if is_usable(&endpoint, TransferType::Bulk, Direction::HostToDevice) {
                        bulk_out.get_or_insert(endpoint);
                    }
                    if let (Some(bulk_in), Some(bulk_out)) = (*bulk_in, *bulk_out) {
                        return Ok(ethernet_device(
                            header.configuration_value(),
                            ready,
                            *alternate_setting,
                            bulk_in,
                            bulk_out,
                        ));
                    }
                }
                _ => {}
            },
            WalkedDescriptor::InterfaceAssociation(_)
            | WalkedDescriptor::EndpointCompanion { .. } => {}
        }
    }
    let (left, incomplete) = state.leave();
    if let State::Waiting(ready) = left {
        return Err(EthernetDeviceError::NoDataInterface {
            interface: ready.data_interface,
        });
    }
    Err(incomplete
        .or(refusal)
        .unwrap_or(EthernetDeviceError::NoEthernetFunction))
}

/// The Ethernet function of a complete pair.
fn ethernet_device(
    configuration: u8,
    ready: &Ready,
    alternate_setting: u8,
    bulk_in: EndpointDescriptor,
    bulk_out: EndpointDescriptor,
) -> EthernetDevice {
    EthernetDevice {
        configuration,
        model: ready.model,
        control_interface: ready.control.number(),
        mac_address_string_index: ready.mac_address_string_index,
        maximum_segment_size_bytes: ready.maximum_segment_size_bytes,
        network_control_model_release_binary_coded_decimal: ready.ncm_version,
        network_capabilities: ready.ncm_capabilities,
        notification_endpoint: ready.notification.number_and_direction(),
        notification_maximum_packet_size_bytes: ready.notification.maximum_packet_size_bytes(),
        notification_interval: ready.notification.interval(),
        data_interface: ready.data_interface,
        data_alternate_setting: alternate_setting,
        bulk_in_endpoint: bulk_in.number_and_direction(),
        bulk_in_maximum_packet_size_bytes: bulk_in.maximum_packet_size_bytes(),
        bulk_out_endpoint: bulk_out.number_and_direction(),
        bulk_out_maximum_packet_size_bytes: bulk_out.maximum_packet_size_bytes(),
    }
}

/// **Why bytes are not a `GET_NTB_PARAMETERS` reply.** Each names what broke the rule.
///
/// A later release may add a refusal, so a `match` on it ends in a wildcard arm.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum TransferBlockParametersError {
    /// Not 28 bytes.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    WrongLength {
        /// How many bytes there were.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        received_length_bytes: usize,
    },
    /// A `wLength` field other than 28, the length NCM 1.0 sets for the structure.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    WrongStatedLength {
        /// (`stated_length_bytes`, `wLength` in NCM 1.0 table 7-3): the length the reply states.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        #[doc(alias = "wLength")]
        stated_length_bytes: u16,
    },
}

/// One line in lower case with no closing period, naming what broke the rule.
impl core::fmt::Display for TransferBlockParametersError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::WrongLength {
                received_length_bytes,
            } => write!(
                f,
                "transfer block parameters of {received_length_bytes} bytes, not 28"
            ),
            Self::WrongStatedLength {
                stated_length_bytes,
            } => write!(
                f,
                "transfer block parameters that state {stated_length_bytes} bytes, not 28"
            ),
        }
    }
}

impl core::error::Error for TransferBlockParametersError {}

/// **The `GET_NTB_PARAMETERS` reply** (NCM 1.0 section 7.2.1, table 7-3): which block formats the
/// device takes, the longest block it sends and takes, and where it asks the frames and datagram
/// pointers of each direction to start. Only [`TransferBlockParameters::parse`] builds one.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "NTB_PARAMETERS")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TransferBlockParameters {
    /// `bmNtbFormatsSupported`.
    formats: u16,
    /// `dwNtbInMaxSize`.
    in_maximum_block_size_bytes: u32,
    /// `wNdpInDivisor`, `wNdpInPayloadRemainder` and `wNdpInAlignment`.
    in_layout: [u16; 3],
    /// `dwNtbOutMaxSize`.
    out_maximum_block_size_bytes: u32,
    /// `wNdpOutDivisor`, `wNdpOutPayloadRemainder` and `wNdpOutAlignment`.
    out_layout: [u16; 3],
    /// `wNtbOutMaxDatagrams`.
    out_maximum_datagrams: u16,
}

impl TransferBlockParameters {
    /// Read the 28 bytes of a `GET_NTB_PARAMETERS` reply. The values are the device's own; the
    /// layouts are checked only when [`in_layout`](Self::in_layout) or
    /// [`out_layout`](Self::out_layout) asks for one.
    ///
    /// # Errors
    ///
    /// [`TransferBlockParametersError::WrongLength`] unless the reply is 28 bytes, and
    /// [`TransferBlockParametersError::WrongStatedLength`] when its `wLength` is not 28.
    ///
    /// # Examples
    ///
    /// A device that takes 16-bit blocks of up to 16 KiB each way, asks the frames it receives to
    /// start 2 bytes past a multiple of 4, and takes up to 32 frames in a block:
    /// ```
    /// use universal_serial_bus_host::ethernet_device::TransferBlockParameters;
    ///
    /// let parameters = TransferBlockParameters::parse(&[
    ///     28, 0, 1, 0, 0, 0x40, 0, 0, 4, 0, 0, 0, 4, 0, 0, 0, //
    ///     0, 0x40, 0, 0, 4, 0, 2, 0, 4, 0, 32, 0,
    /// ])
    /// .unwrap();
    /// assert!(parameters.supports_transfer_block_16_bit());
    /// assert!(!parameters.supports_transfer_block_32_bit());
    /// assert_eq!(parameters.out_maximum_block_size_bytes(), 16_384);
    /// assert_eq!(parameters.out_maximum_datagrams(), 32);
    /// let layout = parameters.out_layout().unwrap();
    /// assert_eq!((layout.divisor_bytes(), layout.remainder_bytes()), (4, 2));
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn parse(bytes: &[u8]) -> Result<TransferBlockParameters, TransferBlockParametersError> {
        let Ok(bytes) = <&[u8; TRANSFER_BLOCK_PARAMETERS_BYTES]>::try_from(bytes) else {
            return Err(TransferBlockParametersError::WrongLength {
                received_length_bytes: bytes.len(),
            });
        };
        let word = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]);
        let long = |at: usize| {
            u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
        };
        let stated_length_bytes = word(0);
        if usize::from(stated_length_bytes) != TRANSFER_BLOCK_PARAMETERS_BYTES {
            return Err(TransferBlockParametersError::WrongStatedLength {
                stated_length_bytes,
            });
        }
        Ok(TransferBlockParameters {
            formats: word(2),
            in_maximum_block_size_bytes: long(4),
            in_layout: [word(8), word(10), word(12)],
            out_maximum_block_size_bytes: long(16),
            out_layout: [word(20), word(22), word(24)],
            out_maximum_datagrams: word(26),
        })
    }

    /// Bit 0 of `bmNtbFormatsSupported`: the device takes 16-bit transfer blocks, which NCM 1.0
    /// requires of every device.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "bmNtbFormatsSupported")]
    #[must_use]
    pub const fn supports_transfer_block_16_bit(&self) -> bool {
        self.formats & 0x0001 != 0
    }

    /// Bit 1 of `bmNtbFormatsSupported`: the device also takes 32-bit transfer blocks, which this
    /// crate does not read or build.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "bmNtbFormatsSupported")]
    #[must_use]
    pub const fn supports_transfer_block_32_bit(&self) -> bool {
        self.formats & 0x0002 != 0
    }

    /// (`in_maximum_block_size_bytes`, `dwNtbInMaxSize`): the longest block the device sends, so
    /// the length of the bulk `IN` transfer the host reads into.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "dwNtbInMaxSize")]
    #[must_use]
    pub const fn in_maximum_block_size_bytes(&self) -> u32 {
        self.in_maximum_block_size_bytes
    }

    /// (`out_maximum_block_size_bytes`, `dwNtbOutMaxSize`): the longest block the device takes
    /// from the host.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "dwNtbOutMaxSize")]
    #[must_use]
    pub const fn out_maximum_block_size_bytes(&self) -> u32 {
        self.out_maximum_block_size_bytes
    }

    /// (`out_maximum_datagrams`, `wNtbOutMaxDatagrams`): the most frames the device takes in one
    /// block, or 0 when it states no limit.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "wNtbOutMaxDatagrams")]
    #[must_use]
    pub const fn out_maximum_datagrams(&self) -> u16 {
        self.out_maximum_datagrams
    }

    /// `wNdpInDivisor`, `wNdpInPayloadRemainder` and `wNdpInAlignment`: where the device places
    /// the frames and datagram pointers of the blocks it sends. [`transfer_block_16_bit`]'s reader takes
    /// a frame wherever it lies, so a host needs this only to check the device.
    ///
    /// # Errors
    ///
    /// What [`BlockLayout::new`] refuses.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "wNdpInDivisor")]
    #[doc(alias = "wNdpInPayloadRemainder")]
    #[doc(alias = "wNdpInAlignment")]
    pub const fn in_layout(&self) -> Result<BlockLayout, TransferBlock16BitBuildError> {
        let [divisor, remainder, alignment] = self.in_layout;
        BlockLayout::new(divisor, remainder, alignment)
    }

    /// `wNdpOutDivisor`, `wNdpOutPayloadRemainder` and `wNdpOutAlignment`: where the device asks
    /// the host to place the frames and datagram pointers of the blocks it sends, the layout
    /// [`build_transfer_block_16_bit`](transfer_block_16_bit::build_transfer_block_16_bit) takes.
    ///
    /// # Errors
    ///
    /// What [`BlockLayout::new`] refuses. The value is refused, not replaced by a usable one, so
    /// the caller sees what the device reported.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "wNdpOutDivisor")]
    #[doc(alias = "wNdpOutPayloadRemainder")]
    #[doc(alias = "wNdpOutAlignment")]
    pub const fn out_layout(&self) -> Result<BlockLayout, TransferBlock16BitBuildError> {
        let [divisor, remainder, alignment] = self.out_layout;
        BlockLayout::new(divisor, remainder, alignment)
    }
}

/// **Why bytes are not an Ethernet notification.** Each names what broke the rule.
///
/// A later release may add a refusal, so a `match` on it ends in a wildcard arm.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum NotificationError {
    /// Not the length the notification has: eight bytes for `NETWORK_CONNECTION`, sixteen for
    /// `CONNECTION_SPEED_CHANGE`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    WrongLength {
        /// How many bytes there were.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        received_length_bytes: usize,
        /// How many the notification holds.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        needed_bytes: usize,
    },
    /// A notification of another kind, or one whose `wValue` or `wLength` is not what ECM 1.2
    /// section 6.3 sets.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    NotThisNotification,
}

/// One line in lower case with no closing period, naming what broke the rule.
impl core::fmt::Display for NotificationError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::WrongLength {
                received_length_bytes,
                needed_bytes,
            } => write!(
                f,
                "a notification of {received_length_bytes} bytes, not {needed_bytes}"
            ),
            Self::NotThisNotification => f.write_str("not this Ethernet notification"),
        }
    }
}

impl core::error::Error for NotificationError {}

/// The `bmRequestType` of every notification: a class request from an interface (CDC 1.2 section
/// 6.3).
const NOTIFICATION_REQUEST_TYPE: u8 = 0xa1;

/// **A `NETWORK_CONNECTION` notification** (ECM 1.2 section 6.3.1): the device reports whether its
/// network is connected.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NetworkConnection {
    /// The interface the notification named in `wIndex`.
    interface: u16,
    /// `wValue`: 1 connected, 0 disconnected.
    connected: bool,
}

impl NetworkConnection {
    /// Read the eight bytes of a `NETWORK_CONNECTION` notification.
    ///
    /// # Errors
    ///
    /// [`NotificationError::WrongLength`] unless the reply is eight bytes, and
    /// [`NotificationError::NotThisNotification`] for another notification or a `wValue` above 1.
    ///
    /// # Examples
    ///
    /// A device on interface 0 reporting its network connected:
    /// ```
    /// use universal_serial_bus_host::ethernet_device::{NetworkConnection, NotificationError};
    ///
    /// # fn main() -> Result<(), NotificationError> {
    /// let connection = NetworkConnection::parse(&[0xa1, 0x00, 1, 0, 0, 0, 0, 0])?;
    /// assert!(connection.is_connected());
    /// assert_eq!(connection.interface(), 0);
    /// # Ok(())
    /// # }
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn parse(bytes: &[u8]) -> Result<NetworkConnection, NotificationError> {
        let &[
            request_type,
            notification,
            value_0,
            value_1,
            index_0,
            index_1,
            0,
            0,
        ] = bytes
        else {
            return Err(match bytes.len() {
                NETWORK_CONNECTION_NOTIFICATION_BYTES => NotificationError::NotThisNotification,
                received_length_bytes => NotificationError::WrongLength {
                    received_length_bytes,
                    needed_bytes: NETWORK_CONNECTION_NOTIFICATION_BYTES,
                },
            });
        };
        if request_type != NOTIFICATION_REQUEST_TYPE || notification != NETWORK_CONNECTION {
            return Err(NotificationError::NotThisNotification);
        }
        let connected = match u16::from_le_bytes([value_0, value_1]) {
            0 => false,
            1 => true,
            _ => return Err(NotificationError::NotThisNotification),
        };
        Ok(NetworkConnection {
            interface: u16::from_le_bytes([index_0, index_1]),
            connected,
        })
    }

    /// The interface the notification came from, as `wIndex` names it.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn interface(&self) -> u16 {
        self.interface
    }

    /// Whether the device reports its network connected.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn is_connected(&self) -> bool {
        self.connected
    }
}

/// **A `CONNECTION_SPEED_CHANGE` notification** (ECM 1.2 section 6.3.2): the device reports the
/// new downlink and uplink rates of its link, in bits per second.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConnectionSpeedChange {
    /// The interface the notification named in `wIndex`.
    interface: u16,
    /// `DLBitRate`: the rate of the bulk `IN` direction.
    downlink_bits_per_second: u32,
    /// `ULBitRate`: the rate of the bulk `OUT` direction.
    uplink_bits_per_second: u32,
}

impl ConnectionSpeedChange {
    /// Read the sixteen bytes of a `CONNECTION_SPEED_CHANGE` notification.
    ///
    /// # Errors
    ///
    /// [`NotificationError::WrongLength`] unless the reply is sixteen bytes, and
    /// [`NotificationError::NotThisNotification`] for another notification or a `wLength` other
    /// than 8.
    ///
    /// # Examples
    ///
    /// A device on interface 0 reporting 100 megabits in each direction:
    /// ```
    /// use universal_serial_bus_host::ethernet_device::{ConnectionSpeedChange, NotificationError};
    ///
    /// # fn main() -> Result<(), NotificationError> {
    /// let change = ConnectionSpeedChange::parse(&[
    ///     0xa1, 0x2a, 0, 0, 0, 0, 8, 0, //
    ///     0x00, 0xe1, 0xf5, 0x05, 0x00, 0xe1, 0xf5, 0x05,
    /// ])?;
    /// assert_eq!(change.downlink_bits_per_second(), 100_000_000);
    /// assert_eq!(change.uplink_bits_per_second(), 100_000_000);
    /// # Ok(())
    /// # }
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn parse(bytes: &[u8]) -> Result<ConnectionSpeedChange, NotificationError> {
        let &[
            request_type,
            notification,
            0,
            0,
            index_0,
            index_1,
            8,
            0,
            downlink_0,
            downlink_1,
            downlink_2,
            downlink_3,
            uplink_0,
            uplink_1,
            uplink_2,
            uplink_3,
        ] = bytes
        else {
            return Err(match bytes.len() {
                CONNECTION_SPEED_CHANGE_NOTIFICATION_BYTES => {
                    NotificationError::NotThisNotification
                }
                received_length_bytes => NotificationError::WrongLength {
                    received_length_bytes,
                    needed_bytes: CONNECTION_SPEED_CHANGE_NOTIFICATION_BYTES,
                },
            });
        };
        if request_type != NOTIFICATION_REQUEST_TYPE || notification != CONNECTION_SPEED_CHANGE {
            return Err(NotificationError::NotThisNotification);
        }
        Ok(ConnectionSpeedChange {
            interface: u16::from_le_bytes([index_0, index_1]),
            downlink_bits_per_second: u32::from_le_bytes([
                downlink_0, downlink_1, downlink_2, downlink_3,
            ]),
            uplink_bits_per_second: u32::from_le_bytes([uplink_0, uplink_1, uplink_2, uplink_3]),
        })
    }

    /// The interface the notification came from, as `wIndex` names it.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn interface(&self) -> u16 {
        self.interface
    }

    /// `DLBitRate`: the rate of the bulk `IN` direction, in bits per second.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "DLBitRate")]
    #[must_use]
    pub const fn downlink_bits_per_second(&self) -> u32 {
        self.downlink_bits_per_second
    }

    /// `ULBitRate`: the rate of the bulk `OUT` direction, in bits per second.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "ULBitRate")]
    #[must_use]
    pub const fn uplink_bits_per_second(&self) -> u32 {
        self.uplink_bits_per_second
    }
}

/// **Either notification of ECM 1.2 section 6.3.** A later release may read another, so a `match`
/// on it ends in a wildcard arm.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Notification {
    /// A `NETWORK_CONNECTION` notification.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    NetworkConnection(NetworkConnection),
    /// A `CONNECTION_SPEED_CHANGE` notification.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    ConnectionSpeedChange(ConnectionSpeedChange),
}

impl Notification {
    /// Read either notification by its code in the second byte.
    ///
    /// # Errors
    ///
    /// What the two parsers refuse, or [`NotificationError::NotThisNotification`] for a
    /// notification of another kind.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::ethernet_device::{Notification, NotificationError};
    ///
    /// # fn main() -> Result<(), NotificationError> {
    /// let notification = Notification::parse(&[0xa1, 0x00, 0, 0, 3, 0, 0, 0])?;
    /// assert!(matches!(
    ///     notification,
    ///     Notification::NetworkConnection(connection) if connection.interface() == 3
    /// ));
    /// # Ok(())
    /// # }
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn parse(bytes: &[u8]) -> Result<Notification, NotificationError> {
        match bytes.get(1) {
            Some(&NETWORK_CONNECTION) => {
                NetworkConnection::parse(bytes).map(Notification::NetworkConnection)
            }
            Some(&CONNECTION_SPEED_CHANGE) => {
                ConnectionSpeedChange::parse(bytes).map(Notification::ConnectionSpeedChange)
            }
            _ => Err(NotificationError::NotThisNotification),
        }
    }
}

/// **Each notification of one interrupt transfer, in order** (CDC 1.2 section 6.3): a device may
/// send several in a transfer, such as `NETWORK_CONNECTION` followed by `CONNECTION_SPEED_CHANGE`
/// in 24 bytes. Each notification's length is its eight-byte header and the `wLength` bytes after
/// it, as FreeBSD's `cdce_intr_read_callback` steps through them.
///
/// The iterator yields what [`Notification::parse`] answers for each whole notification, so a
/// notification of another kind yields [`NotificationError::NotThisNotification`] and the next
/// one follows. A transfer that ends inside a header, or before the end a header's `wLength` sets,
/// yields [`NotificationError::WrongLength`] for the bytes left, and the iterator ends there. A
/// notification split across transfers is not joined.
///
/// # Examples
///
/// ```
/// use universal_serial_bus_host::ethernet_device::{notifications, Notification};
///
/// let transfer = [
///     0xa1, 0x00, 1, 0, 0, 0, 0, 0, // NETWORK_CONNECTION: connected
///     0xa1, 0x2a, 0, 0, 0, 0, 8, 0, // CONNECTION_SPEED_CHANGE
///     0x80, 0x96, 0x98, 0, 0x80, 0x96, 0x98, 0, // 10 Mb/s each way
/// ];
/// let mut read = notifications(&transfer);
/// assert!(matches!(
///     read.next(),
///     Some(Ok(Notification::NetworkConnection(connection))) if connection.is_connected()
/// ));
/// assert!(matches!(
///     read.next(),
///     Some(Ok(Notification::ConnectionSpeedChange(change)))
///         if change.downlink_bits_per_second() == 10_000_000
/// ));
/// assert!(read.next().is_none());
/// ```
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const fn notifications(transfer: &[u8]) -> Notifications<'_> {
    Notifications { rest: transfer }
}

/// **The iterator [`notifications`] returns.** It ends after the last whole notification, or after
/// the refusal of a transfer that ends inside one.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone)]
pub struct Notifications<'a> {
    /// The bytes of the transfer not yet read.
    rest: &'a [u8],
}

impl Iterator for Notifications<'_> {
    type Item = Result<Notification, NotificationError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.rest.is_empty() {
            return None;
        }
        let received_length_bytes = self.rest.len();
        let &[_, _, _, _, _, _, length_0, length_1, ..] = self.rest else {
            self.rest = &[];
            return Some(Err(NotificationError::WrongLength {
                received_length_bytes,
                needed_bytes: NOTIFICATION_HEADER_BYTES,
            }));
        };
        let needed_bytes =
            NOTIFICATION_HEADER_BYTES + usize::from(u16::from_le_bytes([length_0, length_1]));
        let Some((notification, rest)) = self.rest.split_at_checked(needed_bytes) else {
            self.rest = &[];
            return Some(Err(NotificationError::WrongLength {
                received_length_bytes,
                needed_bytes,
            }));
        };
        self.rest = rest;
        Some(Notification::parse(notification))
    }
}

impl core::iter::FusedIterator for Notifications<'_> {}

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod verification {
    use super::*;

    /// Falsification: replayable `falsifications/ethernet_device.verification.the_ecm_match_is_total_and_accepts_only_a_whole_function.patch`
    /// **The ECM match never panics, and what it accepts is a whole function**: a communications
    /// interface of class 2, subclass 6 or 13, protocol 0, whose union names it and whose data
    /// interface follows with a bulk `IN` and a bulk `OUT` endpoint in one alternate setting, each
    /// numbered above 0 with packets of at least a byte. For every configuration in the 94-byte
    /// shape of the Huawei E3372, cut at every length: the descriptors' lengths and types, the
    /// functional descriptors' subtypes and the interface numbers are fixed, and every other byte
    /// is the solver's. The walk takes one step per descriptor, so an unwind bound of 13 covers it.
    #[kani::proof]
    #[kani::unwind(13)]
    fn the_ecm_match_is_total_and_accepts_only_a_whole_function() {
        let mut bytes: [u8; 94] = kani::any();
        let shape: [(usize, u8, u8); 12] = [
            (0, 9, 2),
            (9, 9, 4),
            (18, 5, 0x24),
            (23, 5, 0x24),
            (28, 13, 0x24),
            (41, 7, 5),
            (48, 9, 4),
            (57, 7, 5),
            (64, 7, 5),
            (71, 9, 4),
            (80, 7, 5),
            (87, 7, 5),
        ];
        for (offset, length, kind) in shape {
            bytes[offset] = length;
            bytes[offset + 1] = kind;
        }
        for (offset, subtype) in [(20, 0x00), (25, 0x06), (30, 0x0f)] {
            bytes[offset] = subtype;
        }
        // The identifiers the walk reads to reach a function: interface 0 controls interface 1,
        // which is the class 10 interface, and the mass storage interface stays no control.
        bytes[11] = 0;
        bytes[12] = 0;
        bytes[14] = CLASS_COMMUNICATIONS;
        bytes[15] = SUBCLASS_ETHERNET_NETWORKING_CONTROL_MODEL;
        bytes[16] = PROTOCOL_NONE;
        bytes[26] = 0;
        bytes[27] = 1;
        bytes[50] = 1;
        bytes[53] = CLASS_DATA;
        bytes[73] = 2;
        bytes[74] = 0;
        bytes[76] = 0x08;
        bytes[77] = 0x06;
        bytes[78] = 0x50;
        let len: usize = kani::any();
        kani::assume(len <= bytes.len());
        let found = find_ethernet_device(&bytes[..len]);
        if let Ok(ethernet) = found {
            assert!(
                ethernet.model() == EthernetModel::EthernetControlModel,
                "the model the subclass names"
            );
            assert!(
                ethernet.control_interface() == bytes[11],
                "the communications interface"
            );
            assert!(bytes[26] == bytes[11], "the union names its own interface");
            assert!(
                ethernet.data_interface() == bytes[27],
                "the data interface the union names"
            );
            assert!(
                ethernet.mac_address_string_index() == bytes[31],
                "iMACAddress"
            );
            assert!(
                ethernet.maximum_segment_size_bytes() == u16::from_le_bytes([bytes[36], bytes[37]]),
                "wMaxSegmentSize"
            );
            assert!(
                ethernet.notification_endpoint() == bytes[43] & 0x8f
                    && ethernet.notification_endpoint() & 0x80 != 0
                    && ethernet.notification_endpoint() & 0x0f != 0,
                "an interrupt IN notification endpoint, never endpoint zero"
            );
            assert!(
                ethernet.data_alternate_setting() == bytes[51],
                "the data interface's alternate setting"
            );
            let endpoints = [bytes[59] & 0x8f, bytes[66] & 0x8f];
            assert!(
                endpoints.contains(&ethernet.bulk_in_endpoint())
                    && endpoints.contains(&ethernet.bulk_out_endpoint())
                    && ethernet.bulk_in_endpoint() & 0x80 != 0
                    && ethernet.bulk_in_endpoint() & 0x0f != 0
                    && ethernet.bulk_out_endpoint() & 0x80 == 0
                    && ethernet.bulk_out_endpoint() & 0x0f != 0,
                "the two bulk endpoints, one IN and one OUT, never endpoint zero"
            );
            assert!(
                ethernet.notification_maximum_packet_size_bytes() != 0
                    && ethernet.bulk_in_maximum_packet_size_bytes() != 0
                    && ethernet.bulk_out_maximum_packet_size_bytes() != 0,
                "packets of a byte or more"
            );
        }
        // Not vacuous: some configuration of this shape is an Ethernet function.
        kani::cover!(found.is_ok());
    }

    /// Falsification: replayable `falsifications/ethernet_device.verification.the_ncm_match_is_total_and_accepts_only_a_whole_function.patch`
    /// **The NCM match never panics, and what it accepts is a whole function**: the same contract
    /// as the ECM harness, over the 94-byte shape of the Google Pixel 6a, with an interface
    /// association, the NCM functional descriptor, and a data interface whose pair is at
    /// alternate setting 1. The descriptors' lengths and types, the functional descriptors'
    /// subtypes and the interface numbers are fixed, and every other byte is the solver's. The
    /// walk takes one step per descriptor, so an unwind bound of 13 covers it.
    #[kani::proof]
    #[kani::unwind(13)]
    fn the_ncm_match_is_total_and_accepts_only_a_whole_function() {
        let mut bytes: [u8; 94] = kani::any();
        let shape: [(usize, u8, u8); 12] = [
            (0, 9, 2),
            (9, 8, 11),
            (17, 9, 4),
            (26, 5, 0x24),
            (31, 5, 0x24),
            (36, 13, 0x24),
            (49, 6, 0x24),
            (55, 7, 5),
            (62, 9, 4),
            (71, 9, 4),
            (80, 7, 5),
            (87, 7, 5),
        ];
        for (offset, length, kind) in shape {
            bytes[offset] = length;
            bytes[offset + 1] = kind;
        }
        for (offset, subtype) in [(28, 0x00), (33, 0x06), (38, 0x0f), (51, 0x1a)] {
            bytes[offset] = subtype;
        }
        // The identifiers the walk reads: interface 0 controls interface 1, whose pair is at
        // alternate setting 1, and no second control interface follows.
        bytes[19] = 0;
        bytes[20] = 0;
        bytes[22] = CLASS_COMMUNICATIONS;
        bytes[23] = SUBCLASS_NETWORK_CONTROL_MODEL;
        bytes[24] = PROTOCOL_NONE;
        bytes[34] = 0;
        bytes[35] = 1;
        bytes[64] = 1;
        bytes[67] = CLASS_DATA;
        bytes[73] = 1;
        bytes[76] = CLASS_DATA;
        let len: usize = kani::any();
        kani::assume(len <= bytes.len());
        let found = find_ethernet_device(&bytes[..len]);
        if let Ok(ethernet) = found {
            assert!(
                ethernet.model() == EthernetModel::NetworkControlModel,
                "the network control model"
            );
            assert!(
                ethernet.control_interface() == bytes[19],
                "the communications interface"
            );
            assert!(bytes[34] == bytes[19], "the union names its own interface");
            assert!(
                ethernet.data_interface() == bytes[35],
                "the data interface the union names"
            );
            assert!(
                ethernet.mac_address_string_index() == bytes[39],
                "iMACAddress"
            );
            assert!(
                ethernet.maximum_segment_size_bytes() == u16::from_le_bytes([bytes[44], bytes[45]]),
                "wMaxSegmentSize"
            );
            assert!(
                ethernet.network_control_model_release_binary_coded_decimal()
                    == Some(u16::from_le_bytes([bytes[52], bytes[53]])),
                "bcdNcmVersion"
            );
            assert!(
                ethernet.network_capabilities() == Some(bytes[54]),
                "bmNetworkCapabilities"
            );
            assert!(
                ethernet.notification_endpoint() == bytes[57] & 0x8f
                    && ethernet.notification_endpoint() & 0x80 != 0
                    && ethernet.notification_endpoint() & 0x0f != 0,
                "an interrupt IN notification endpoint, never endpoint zero"
            );
            assert!(
                ethernet.data_alternate_setting() == bytes[74],
                "the alternate setting whose endpoints the walk paired"
            );
            let endpoints = [bytes[82] & 0x8f, bytes[89] & 0x8f];
            assert!(
                endpoints.contains(&ethernet.bulk_in_endpoint())
                    && endpoints.contains(&ethernet.bulk_out_endpoint())
                    && ethernet.bulk_in_endpoint() & 0x80 != 0
                    && ethernet.bulk_in_endpoint() & 0x0f != 0
                    && ethernet.bulk_out_endpoint() & 0x80 == 0
                    && ethernet.bulk_out_endpoint() & 0x0f != 0,
                "the two bulk endpoints, one IN and one OUT, never endpoint zero"
            );
            assert!(
                ethernet.notification_maximum_packet_size_bytes() != 0
                    && ethernet.bulk_in_maximum_packet_size_bytes() != 0
                    && ethernet.bulk_out_maximum_packet_size_bytes() != 0,
                "packets of a byte or more"
            );
        }
        // Not vacuous: some configuration of this shape is an NCM function.
        kani::cover!(found.is_ok());
    }

    /// Falsification: replayable `falsifications/ethernet_device.verification.the_ethernet_notifications_are_total_and_accept_only_their_own.patch`
    /// **Both notification parsers never panic, and each accepts only its own notification**: eight
    /// bytes of a class request from an interface with the `NETWORK_CONNECTION` code, a `wValue` of
    /// 0 or 1 and no data, or sixteen bytes with the `CONNECTION_SPEED_CHANGE` code and eight bytes
    /// of rates. For every byte string of up to 16 bytes.
    #[kani::proof]
    fn the_ethernet_notifications_are_total_and_accept_only_their_own() {
        let bytes: [u8; 16] = kani::any();
        let len: usize = kani::any();
        kani::assume(len <= bytes.len());
        let connection = NetworkConnection::parse(&bytes[..len]);
        let change = ConnectionSpeedChange::parse(&bytes[..len]);
        let notification = Notification::parse(&bytes[..len]);
        if let Ok(connection) = connection {
            assert!(len == NETWORK_CONNECTION_NOTIFICATION_BYTES, "eight bytes");
            assert!(
                bytes[0] == NOTIFICATION_REQUEST_TYPE && bytes[1] == NETWORK_CONNECTION,
                "a network connection notification"
            );
            assert!(bytes[6..8] == [0, 0], "no data");
            assert!(
                bytes[2..4] == [0, 0] || bytes[2..4] == [1, 0],
                "a defined wValue"
            );
            assert!(
                connection.interface() == u16::from_le_bytes([bytes[4], bytes[5]]),
                "the interface named"
            );
            assert!(
                connection.is_connected() == (bytes[2] == 1),
                "the value read"
            );
        }
        if let Ok(change) = change {
            assert!(
                len == CONNECTION_SPEED_CHANGE_NOTIFICATION_BYTES,
                "sixteen bytes"
            );
            assert!(
                bytes[0] == NOTIFICATION_REQUEST_TYPE && bytes[1] == CONNECTION_SPEED_CHANGE,
                "a connection speed change notification"
            );
            assert!(
                bytes[2..4] == [0, 0] && bytes[6..8] == [8, 0],
                "value 0 and length 8"
            );
            assert!(
                change.downlink_bits_per_second()
                    == u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]),
                "DLBitRate"
            );
            assert!(
                change.uplink_bits_per_second()
                    == u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]),
                "ULBitRate"
            );
        }
        match notification {
            Ok(Notification::NetworkConnection(connection)) => {
                assert!(NetworkConnection::parse(&bytes[..len]) == Ok(connection));
            }
            Ok(Notification::ConnectionSpeedChange(change)) => {
                assert!(ConnectionSpeedChange::parse(&bytes[..len]) == Ok(change));
            }
            Err(_) => {
                assert!(
                    connection.is_err() && change.is_err(),
                    "no parser accepted it"
                );
            }
        }
        // Not vacuous: each notification is read.
        kani::cover!(connection.is_ok());
        kani::cover!(change.is_ok());
    }

    /// Falsification: replayable `falsifications/ethernet_device.verification.the_parameters_reader_is_total_and_reads_each_field.patch`
    /// **The `GET_NTB_PARAMETERS` reader never panics, and reads each field where NCM 1.0 table 7-3
    /// puts it**: it accepts only 28 bytes that state 28 in `wLength`, and each layout it yields is
    /// the one [`BlockLayout::new`] answers for the three words. For every byte string of up to 28
    /// bytes.
    #[kani::proof]
    fn the_parameters_reader_is_total_and_reads_each_field() {
        let bytes: [u8; TRANSFER_BLOCK_PARAMETERS_BYTES] = kani::any();
        let len: usize = kani::any();
        kani::assume(len <= bytes.len());
        let word = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]);
        let long = |at: usize| {
            u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
        };
        let read = TransferBlockParameters::parse(&bytes[..len]);
        if let Ok(parameters) = read {
            assert!(len == 28 && word(0) == 28, "28 bytes that state 28");
            assert!(
                parameters.supports_transfer_block_16_bit() == (bytes[2] & 1 != 0)
                    && parameters.supports_transfer_block_32_bit() == (bytes[2] & 2 != 0),
                "bmNtbFormatsSupported"
            );
            assert!(
                parameters.in_maximum_block_size_bytes() == long(4),
                "dwNtbInMaxSize"
            );
            assert!(
                parameters.out_maximum_block_size_bytes() == long(16),
                "dwNtbOutMaxSize"
            );
            assert!(
                parameters.out_maximum_datagrams() == word(26),
                "wNtbOutMaxDatagrams"
            );
            assert!(
                parameters.in_layout() == BlockLayout::new(word(8), word(10), word(12)),
                "the in layout"
            );
            assert!(
                parameters.out_layout() == BlockLayout::new(word(20), word(22), word(24)),
                "the out layout"
            );
        } else {
            assert!(len != 28 || word(0) != 28, "a refusal names a real fault");
        }
        // Not vacuous: a reply is read, and its out layout is usable.
        kani::cover!(read.is_ok_and(|parameters| parameters.out_layout().is_ok()));
    }

    /// Falsification: replayable `falsifications/ethernet_device.verification.the_notification_walk_is_total_and_reads_each_whole_notification.patch`
    /// **The walk over one transfer never panics, and reads each notification whole**: every item
    /// it yields comes from the bytes the headers before it leave, the lengths of the whole
    /// notifications it reads add up to at most the transfer, and a refusal of a cut notification is
    /// the last item. For every transfer of up to 24 bytes, the length of the two notifications of
    /// ECM 1.2 back to back. Each item takes eight bytes or ends the walk, so four steps cover it.
    #[kani::proof]
    #[kani::unwind(5)]
    fn the_notification_walk_is_total_and_reads_each_whole_notification() {
        let bytes: [u8; 24] = kani::any();
        let len: usize = kani::any();
        kani::assume(len <= bytes.len());
        let transfer = &bytes[..len];
        let mut walk = notifications(transfer);
        let mut offset = 0;
        let mut items = 0;
        while let Some(item) = walk.next() {
            items += 1;
            assert!(items <= 4, "one item per eight bytes, and one refusal");
            assert!(offset < len, "an item only while bytes are left");
            let rest = &transfer[offset..];
            if let Err(NotificationError::WrongLength {
                received_length_bytes,
                needed_bytes,
            }) = item
            {
                if received_length_bytes == rest.len() && needed_bytes > rest.len() {
                    assert!(walk.next().is_none(), "a cut notification ends the walk");
                    break;
                }
            }
            let stated =
                NOTIFICATION_HEADER_BYTES + usize::from(u16::from_le_bytes([rest[6], rest[7]]));
            assert!(stated <= rest.len(), "a whole notification");
            assert!(
                item == Notification::parse(&rest[..stated]),
                "what the parser answers for it"
            );
            offset += stated;
        }
        assert!(offset <= len, "no byte past the transfer");
        // Not vacuous: two notifications are read from one transfer.
        kani::cover!(items == 2 && offset == len && len == 24);
    }

    /// Falsification: replayable `falsifications/ethernet_device.verification.the_ethernet_networking_descriptor_reads_each_field.patch`
    /// **The Ethernet networking descriptor never panics, and reads each field from its own
    /// byte**: for up to sixteen bytes whose type, subtype and declared length are the
    /// descriptor's, every field of ECM 1.2 table 3 comes from the offset the table gives it. A
    /// buffer shorter than the declared length is refused.
    #[kani::proof]
    fn the_ethernet_networking_descriptor_reads_each_field() {
        let mut bytes: [u8; 16] = kani::any();
        bytes[0] = ETHERNET_NETWORKING_DESCRIPTOR_BYTES as u8;
        bytes[1] = CLASS_SPECIFIC_INTERFACE_DESCRIPTOR_TYPE;
        bytes[2] = ETHERNET_NETWORKING;
        let len: usize = kani::any();
        kani::assume(len <= bytes.len());
        let parsed = EthernetNetworkingDescriptor::parse(&bytes[..len]);
        if let Ok(descriptor) = parsed {
            let statistics = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
            let multicast_filters = u16::from_le_bytes([bytes[10], bytes[11]]);
            assert_eq!(
                descriptor.length_bytes(),
                ETHERNET_NETWORKING_DESCRIPTOR_BYTES as u8,
                "bFunctionLength"
            );
            assert_eq!(
                descriptor.mac_address_string_index(),
                bytes[3],
                "iMACAddress"
            );
            assert_eq!(
                descriptor.ethernet_statistics(),
                statistics,
                "bmEthernetStatistics"
            );
            assert_eq!(
                descriptor.maximum_segment_size_bytes(),
                u16::from_le_bytes([bytes[8], bytes[9]]),
                "wMaxSegmentSize"
            );
            assert_eq!(
                descriptor.number_of_multicast_filters(),
                multicast_filters & 0x7fff,
                "wNumberMCFilters bits 14:0"
            );
            assert_eq!(
                descriptor.uses_multicast_filter_hashing(),
                multicast_filters & 0x8000 != 0,
                "wNumberMCFilters bit 15"
            );
            assert_eq!(
                descriptor.number_of_power_filters(),
                bytes[12],
                "bNumberPowerFilters"
            );
        } else {
            assert!(
                len < ETHERNET_NETWORKING_DESCRIPTOR_BYTES,
                "only a short buffer is refused"
            );
        }
        // Not vacuous: a whole descriptor is read.
        kani::cover!(parsed.is_ok());
    }

    /// Falsification: replayable `falsifications/ethernet_device.verification.the_network_control_model_descriptor_reads_each_field.patch`
    /// **The NCM descriptor never panics, and reads each field from its own byte**: for up to
    /// eight bytes whose type, subtype and declared length are the descriptor's, the release and
    /// the capabilities come from the offsets NCM 1.0 table 6-2 gives them. A buffer shorter than
    /// the declared length is refused.
    #[kani::proof]
    fn the_network_control_model_descriptor_reads_each_field() {
        let mut bytes: [u8; 8] = kani::any();
        bytes[0] = NETWORK_CONTROL_MODEL_DESCRIPTOR_BYTES as u8;
        bytes[1] = CLASS_SPECIFIC_INTERFACE_DESCRIPTOR_TYPE;
        bytes[2] = NCM;
        let len: usize = kani::any();
        kani::assume(len <= bytes.len());
        let parsed = NetworkControlModelDescriptor::parse(&bytes[..len]);
        if let Ok(descriptor) = parsed {
            assert_eq!(
                descriptor.length_bytes(),
                NETWORK_CONTROL_MODEL_DESCRIPTOR_BYTES as u8,
                "bFunctionLength"
            );
            assert_eq!(
                descriptor.release_binary_coded_decimal(),
                u16::from_le_bytes([bytes[3], bytes[4]]),
                "bcdNcmVersion"
            );
            assert_eq!(descriptor.capabilities(), bytes[5], "bmNetworkCapabilities");
        } else {
            assert!(
                len < NETWORK_CONTROL_MODEL_DESCRIPTOR_BYTES,
                "only a short buffer is refused"
            );
        }
        // Not vacuous: a whole descriptor is read.
        kani::cover!(parsed.is_ok());
    }

    /// Falsification: replayable `falsifications/ethernet_device.verification.the_named_requests_are_laid_out_with_their_fields.patch`
    /// **Every named request places each field where its table does**: for every interface,
    /// statistic selector and transfer block format, the setup packet's request type, request
    /// code, value, index and length are the ones ECM 1.2 table 6 and NCM 1.0 table 7-2 fix.
    #[kani::proof]
    fn the_named_requests_are_laid_out_with_their_fields() {
        let interface: u8 = kani::any();
        let selector: u8 = kani::any();
        let format: u16 = kani::any();
        assert_eq!(
            get_ethernet_statistic(interface, selector).to_le_bytes(),
            [0xa1, 0x44, selector, 0, interface, 0, 4, 0],
            "GET_ETHERNET_STATISTIC"
        );
        assert_eq!(
            get_network_address(interface).to_le_bytes(),
            [0xa1, 0x81, 0, 0, interface, 0, 6, 0],
            "GET_NET_ADDRESS"
        );
        assert_eq!(
            set_network_address(interface).to_le_bytes(),
            [0x21, 0x82, 0, 0, interface, 0, 6, 0],
            "SET_NET_ADDRESS"
        );
        assert_eq!(
            get_transfer_block_format(interface).to_le_bytes(),
            [0xa1, 0x83, 0, 0, interface, 0, 2, 0],
            "GET_NTB_FORMAT"
        );
        assert_eq!(
            set_transfer_block_format(interface, format).to_le_bytes(),
            [
                0x21,
                0x84,
                format as u8,
                (format >> 8) as u8,
                interface,
                0,
                0,
                0
            ],
            "SET_NTB_FORMAT"
        );
        assert_eq!(
            get_transfer_block_input_size(interface).to_le_bytes(),
            [0xa1, 0x85, 0, 0, interface, 0, 8, 0],
            "GET_NTB_INPUT_SIZE"
        );
        assert_eq!(
            set_transfer_block_input_size(interface).to_le_bytes(),
            [0x21, 0x86, 0, 0, interface, 0, 4, 0],
            "SET_NTB_INPUT_SIZE"
        );
        assert_eq!(
            get_maximum_datagram_size(interface).to_le_bytes(),
            [0xa1, 0x87, 0, 0, interface, 0, 2, 0],
            "GET_MAX_DATAGRAM_SIZE"
        );
        assert_eq!(
            set_maximum_datagram_size(interface).to_le_bytes(),
            [0x21, 0x88, 0, 0, interface, 0, 2, 0],
            "SET_MAX_DATAGRAM_SIZE"
        );
        assert_eq!(
            get_crc_mode(interface).to_le_bytes(),
            [0xa1, 0x89, 0, 0, interface, 0, 2, 0],
            "GET_CRC_MODE"
        );
        assert_eq!(
            set_crc_mode(interface, true).to_le_bytes(),
            [0x21, 0x8a, 1, 0, interface, 0, 0, 0],
            "SET_CRC_MODE appends"
        );
        assert_eq!(
            set_crc_mode(interface, false).to_le_bytes(),
            [0x21, 0x8a, 0, 0, interface, 0, 0, 0],
            "SET_CRC_MODE does not append"
        );
    }
}
