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
//! - [`find_ethernet_device`] matches the two interfaces on the chapter 9 [`ConfigurationWalk`],
//!   reading the header, union, Ethernet networking and NCM functional descriptors, the media
//!   access control (MAC) address string index, and the alternate setting of the data interface
//!   that holds both bulk endpoints.
//! - [`set_ethernet_packet_filter`] builds the class request of ECM 1.2 section 6.2 that tells the
//!   device which frames to accept.
//! - [`NetworkConnection::parse`] and [`ConnectionSpeedChange::parse`] read the two notifications
//!   of ECM 1.2 section 6.3, and [`Notification::parse`] reads either.
//! - [`ntb16`] reads and builds the 16-bit transfer blocks of NCM 1.0 section 3, which carry the
//!   frames themselves.
//!
//! The frames on the data interface, the transfers themselves and the encapsulated commands of
//! NCM are the caller's.

pub mod ntb16;

use crate::communications_device::{CLASS_COMMUNICATIONS, CLASS_DATA};
use crate::descriptor::{
    ConfigurationWalk, DescriptorError, EndpointDescriptor, InterfaceDescriptor, TransferType,
    WalkedDescriptor,
};
use crate::request::{Direction, Recipient, RequestKind, RequestType, SetupPacket};

/// The Ethernet networking control model subclass (ECM 1.2 section 3.3, table 4).
#[doc(alias = "ECM")]
pub const SUBCLASS_ETHERNET_NETWORKING_CONTROL_MODEL: u8 = 0x06;
/// The network control model subclass (NCM 1.0 section 4.2, table 4).
#[doc(alias = "NCM")]
pub const SUBCLASS_NETWORK_CONTROL_MODEL: u8 = 0x0d;
/// The protocol code of a control interface that runs no encapsulated command protocol (NCM 1.0
/// section 4.2). ECM 1.2 defines no protocol code for its interface and reports the same 0.
pub const PROTOCOL_NONE: u8 = 0x00;

/// `bDescriptorType` of a functional descriptor in an interface (CDC 1.2 section 5.2.3, table 12).
#[doc(alias = "CS_INTERFACE")]
pub const CLASS_SPECIFIC_INTERFACE_DESCRIPTOR_TYPE: u8 = 0x24;
/// `bDescriptorSubtype` of the header functional descriptor (CDC 1.2 section 5.2.3), which opens
/// the functional descriptors.
const HEADER: u8 = 0x00;
/// `bDescriptorSubtype` of the union functional descriptor.
const UNION: u8 = 0x06;
/// `bDescriptorSubtype` of the Ethernet networking functional descriptor (ECM 1.2 section 5.3).
const ETHERNET_NETWORKING: u8 = 0x0f;
/// `bDescriptorSubtype` of the NCM functional descriptor (NCM 1.0 section 5.2.1).
const NCM: u8 = 0x1a;

/// The class request `SET_ETHERNET_PACKET_FILTER` (ECM 1.2 section 6.2.3), whose `wValue` is a
/// [`PACKET_FILTER_`](PACKET_FILTER_PROMISCUOUS) bitmap.
pub const SET_ETHERNET_PACKET_FILTER: u8 = 0x43;

/// `PACKET_TYPE_PROMISCUOUS`, bit 0 of a packet filter (ECM 1.2 table 12): every frame.
pub const PACKET_FILTER_PROMISCUOUS: u16 = 0x0001;
/// `PACKET_TYPE_ALL_MULTICAST`, bit 1: every multicast frame, without the filter's list.
pub const PACKET_FILTER_ALL_MULTICAST: u16 = 0x0002;
/// `PACKET_TYPE_DIRECTED`, bit 2: the frames addressed to the device's MAC address.
pub const PACKET_FILTER_DIRECTED: u16 = 0x0004;
/// `PACKET_TYPE_BROADCAST`, bit 3: the broadcast frames.
pub const PACKET_FILTER_BROADCAST: u16 = 0x0008;
/// `PACKET_TYPE_MULTICAST`, bit 4: the multicast frames the device's list names.
pub const PACKET_FILTER_MULTICAST: u16 = 0x0010;

/// The notification `NETWORK_CONNECTION` (ECM 1.2 section 6.3.1): the network is connected or
/// disconnected.
pub const NETWORK_CONNECTION: u8 = 0x00;
/// The notification `CONNECTION_SPEED_CHANGE` (ECM 1.2 section 6.3.2): the link's two rates
/// changed.
pub const CONNECTION_SPEED_CHANGE: u8 = 0x2a;

/// How many bytes a notification's header holds: the eight bytes laid out as a setup packet's
/// (CDC 1.2 section 6.3), of which the last two count the bytes after it.
pub const NOTIFICATION_HEADER_BYTES: usize = 8;
/// How many bytes a `NETWORK_CONNECTION` notification holds: a header and no data (ECM 1.2
/// section 6.3.1).
pub const NETWORK_CONNECTION_NOTIFICATION_BYTES: usize = 8;
/// How many bytes a `CONNECTION_SPEED_CHANGE` notification holds: a header and the two rates
/// (ECM 1.2 section 6.3.2).
pub const CONNECTION_SPEED_CHANGE_NOTIFICATION_BYTES: usize = 16;

/// **Which model an Ethernet function speaks.** A later release may read another, so a `match` on
/// it ends in a wildcard arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum EthernetModel {
    /// The Ethernet control model of ECM 1.2: one frame per bulk transfer.
    #[doc(alias = "ECM")]
    EthernetControlModel,
    /// The network control model of NCM 1.0: frames in a 16-bit transfer block.
    #[doc(alias = "NCM")]
    NetworkControlModel,
}

/// **Why no Ethernet function was found.** Each names the fact a person at the bench needs.
///
/// A later release may add a refusal, or a field to one, so a `match` on it ends in a wildcard
/// arm and a pattern on a variant's fields ends in `..`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum EthernetDeviceError {
    /// The configuration itself was refused, before the two interfaces were found.
    Descriptor(DescriptorError),
    /// The configuration has no communications interface of subclass 6 or 13, protocol 0, at
    /// alternate setting 0.
    NoEthernetFunction,
    /// A communications interface without the header, union and Ethernet networking functional
    /// descriptors, or an NCM interface without its NCM functional descriptor. An interface whose
    /// union does not name it as the controlling interface is refused the same way.
    #[non_exhaustive]
    NoFunctionalDescriptor {
        /// The communications interface.
        interface: u8,
    },
    /// A communications interface without an interrupt `IN` endpoint, numbered above 0 with
    /// packets of at least one byte, for its notifications.
    #[non_exhaustive]
    NoNotificationEndpoint {
        /// The communications interface.
        interface: u8,
    },
    /// No interface of class 10 with the number the union names follows the communications
    /// interface.
    #[non_exhaustive]
    NoDataInterface {
        /// The data interface the union named.
        interface: u8,
    },
    /// A data interface whose alternate settings hold no bulk `IN` and bulk `OUT` endpoint pair,
    /// each numbered above 0 with packets of at least one byte.
    #[non_exhaustive]
    NoBulkEndpoint {
        /// The data interface.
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
/// fields are private, each read through a method of the same name.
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
    /// (`maximum_segment_size`, `wMaxSegmentSize` in ECM 1.2 section 5.3): the largest frame the
    /// data interface carries.
    #[doc(alias = "wMaxSegmentSize")]
    maximum_segment_size: u16,
    /// `bcdNcmVersion` of the NCM functional descriptor, and `None` for ECM.
    ncm_version_binary_coded_decimal: Option<u16>,
    /// `bmNetworkCapabilities` of the NCM functional descriptor, and `None` for ECM.
    ncm_network_capabilities: Option<u8>,
    /// The notification endpoint's number and direction (`0x82` for endpoint 2 `IN`), with the
    /// reserved bits 6:4 of `bEndpointAddress` cleared.
    notification_endpoint: u8,
    /// The notification endpoint's packet size in bytes (`wMaxPacketSize` bits 10:0), at least 1.
    notification_maximum_packet_bytes: u16,
    /// The notification endpoint's `bInterval`, as the device sent it.
    notification_interval: u8,
    /// The data interface's number, as the union names it.
    data_interface: u8,
    /// The alternate setting of the data interface that holds the bulk pair.
    data_alternate_setting: u8,
    /// The bulk `IN` endpoint's number and direction, with the reserved bits cleared.
    bulk_in_endpoint: u8,
    /// The bulk `IN` endpoint's packet size in bytes, at least 1.
    bulk_in_maximum_packet_bytes: u16,
    /// The bulk `OUT` endpoint's number and direction, with the reserved bits cleared.
    bulk_out_endpoint: u8,
    /// The bulk `OUT` endpoint's packet size in bytes, at least 1.
    bulk_out_maximum_packet_bytes: u16,
}

impl EthernetDevice {
    /// The `bConfigurationValue` to select with `SET_CONFIGURATION`.
    #[must_use]
    pub const fn configuration(&self) -> u8 {
        self.configuration
    }

    /// The model the communications interface speaks.
    #[must_use]
    pub const fn model(&self) -> EthernetModel {
        self.model
    }

    /// The communications interface's number, for the class requests.
    #[must_use]
    pub const fn control_interface(&self) -> u8 {
        self.control_interface
    }

    /// `iMACAddress` of the Ethernet networking functional descriptor: the string index of the
    /// device's MAC address, or 0 when the device names none.
    #[doc(alias = "iMACAddress")]
    #[must_use]
    pub const fn mac_address_string_index(&self) -> u8 {
        self.mac_address_string_index
    }

    /// (`maximum_segment_size`, `wMaxSegmentSize` in ECM 1.2 section 5.3): the largest frame the
    /// data interface carries.
    #[doc(alias = "wMaxSegmentSize")]
    #[must_use]
    pub const fn maximum_segment_size(&self) -> u16 {
        self.maximum_segment_size
    }

    /// `bcdNcmVersion` of the NCM functional descriptor, and `None` for ECM.
    #[doc(alias = "bcdNcmVersion")]
    #[must_use]
    pub const fn ncm_version_binary_coded_decimal(&self) -> Option<u16> {
        self.ncm_version_binary_coded_decimal
    }

    /// `bmNetworkCapabilities` of the NCM functional descriptor, and `None` for ECM.
    #[doc(alias = "bmNetworkCapabilities")]
    #[must_use]
    pub const fn ncm_network_capabilities(&self) -> Option<u8> {
        self.ncm_network_capabilities
    }

    /// The notification endpoint's number and direction (`0x82` for endpoint 2 `IN`), with the
    /// reserved bits 6:4 of `bEndpointAddress` cleared.
    #[must_use]
    pub const fn notification_endpoint(&self) -> u8 {
        self.notification_endpoint
    }

    /// The notification endpoint's packet size in bytes (`wMaxPacketSize` bits 10:0), at least 1.
    #[must_use]
    pub const fn notification_maximum_packet_bytes(&self) -> u16 {
        self.notification_maximum_packet_bytes
    }

    /// The notification endpoint's `bInterval`, as the device sent it.
    #[must_use]
    pub const fn notification_interval(&self) -> u8 {
        self.notification_interval
    }

    /// The data interface's number, as the union names it.
    #[must_use]
    pub const fn data_interface(&self) -> u8 {
        self.data_interface
    }

    /// The alternate setting of the data interface that holds the bulk pair, to select with
    /// `SET_INTERFACE` when it is not 0.
    #[must_use]
    pub const fn data_alternate_setting(&self) -> u8 {
        self.data_alternate_setting
    }

    /// The bulk `IN` endpoint's number and direction, with the reserved bits cleared.
    #[must_use]
    pub const fn bulk_in_endpoint(&self) -> u8 {
        self.bulk_in_endpoint
    }

    /// The bulk `IN` endpoint's packet size in bytes, at least 1.
    #[must_use]
    pub const fn bulk_in_maximum_packet_bytes(&self) -> u16 {
        self.bulk_in_maximum_packet_bytes
    }

    /// The bulk `OUT` endpoint's number and direction, with the reserved bits cleared.
    #[must_use]
    pub const fn bulk_out_endpoint(&self) -> u8 {
        self.bulk_out_endpoint
    }

    /// The bulk `OUT` endpoint's packet size in bytes, at least 1.
    #[must_use]
    pub const fn bulk_out_maximum_packet_bytes(&self) -> u16 {
        self.bulk_out_maximum_packet_bytes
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
    mac_address_string_index: Option<u8>,
    maximum_segment_size_bytes: Option<u16>,
    ncm_version: Option<u16>,
    ncm_capabilities: Option<u8>,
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
            mac_address_string_index: None,
            maximum_segment_size_bytes: None,
            ncm_version: None,
            ncm_capabilities: None,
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
                mac_address_string_index,
                _,
                _,
                _,
                _,
                segment_0,
                segment_1,
                ..,
            ] if self.header && descriptor.len() >= 13 => {
                self.mac_address_string_index
                    .get_or_insert(mac_address_string_index);
                self.maximum_segment_size_bytes
                    .get_or_insert(u16::from_le_bytes([segment_0, segment_1]));
            }
            [
                _,
                CLASS_SPECIFIC_INTERFACE_DESCRIPTOR_TYPE,
                NCM,
                version_0,
                version_1,
                capabilities,
                ..,
            ] if self.header && descriptor.len() >= 6 => {
                self.ncm_version
                    .get_or_insert(u16::from_le_bytes([version_0, version_1]));
                self.ncm_capabilities.get_or_insert(capabilities);
            }
            _ => {}
        }
    }

    /// The interface's data interface to look for, or the refusal of an incomplete interface.
    fn finish(self) -> Result<Ready, EthernetDeviceError> {
        let interface = self.interface.number();
        let (Some(data_interface), Some(mac_address_string_index), Some(maximum_segment_size)) = (
            self.data_interface,
            self.mac_address_string_index,
            self.maximum_segment_size_bytes,
        ) else {
            return Err(EthernetDeviceError::NoFunctionalDescriptor { interface });
        };
        if self.model == EthernetModel::NetworkControlModel && self.ncm_version.is_none() {
            return Err(EthernetDeviceError::NoFunctionalDescriptor { interface });
        }
        let Some(notification) = self.notification else {
            return Err(EthernetDeviceError::NoNotificationEndpoint { interface });
        };
        Ok(Ready {
            control: self.interface,
            model: self.model,
            data_interface,
            mac_address_string_index,
            maximum_segment_size_bytes: maximum_segment_size,
            ncm_version: self.ncm_version,
            ncm_capabilities: self.ncm_capabilities,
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

    /// The refusal for an incomplete interface of `self`, when a later interface closes it.
    fn closed(self) -> Option<EthernetDeviceError> {
        match self {
            State::Waiting(ready) => Some(EthernetDeviceError::NoDataInterface {
                interface: ready.data_interface,
            }),
            State::Data { ready, .. } => Some(EthernetDeviceError::NoBulkEndpoint {
                interface: ready.data_interface,
            }),
            _ => None,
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
        State::Waiting(ready)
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
            let mut closed = incomplete;
            let next = match left {
                _ if is_ethernet_control(interface) => {
                    closed = left.closed().or(closed);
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
            (next, closed)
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
/// assert_eq!((ethernet.data_interface(), ethernet.mac_address_string_index(), ethernet.maximum_segment_size(), ethernet.bulk_in_endpoint()), (1, 7, 1514, 0x82));
/// # Ok(())
/// # }
/// ```
pub fn find_ethernet_device(configuration: &[u8]) -> Result<EthernetDevice, EthernetDeviceError> {
    let walk = ConfigurationWalk::new(configuration)?;
    let header = walk.header();
    let mut state = State::Outside;
    let mut refusal = None;

    for descriptor in walk {
        match descriptor? {
            WalkedDescriptor::Interface(interface) => {
                let (next, closed) = interface_state(state, &interface);
                state = next;
                refusal = closed.or(refusal);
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
                            header.value(),
                            ready,
                            *alternate_setting,
                            bulk_in,
                            bulk_out,
                        ));
                    }
                }
                _ => {}
            },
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
        maximum_segment_size: ready.maximum_segment_size_bytes,
        ncm_version_binary_coded_decimal: ready.ncm_version,
        ncm_network_capabilities: ready.ncm_capabilities,
        notification_endpoint: ready.notification.number_and_direction(),
        notification_maximum_packet_bytes: ready.notification.maximum_packet_size_bytes(),
        notification_interval: ready.notification.interval(),
        data_interface: ready.data_interface,
        data_alternate_setting: alternate_setting,
        bulk_in_endpoint: bulk_in.number_and_direction(),
        bulk_in_maximum_packet_bytes: bulk_in.maximum_packet_size_bytes(),
        bulk_out_endpoint: bulk_out.number_and_direction(),
        bulk_out_maximum_packet_bytes: bulk_out.maximum_packet_size_bytes(),
    }
}

/// **`SET_ETHERNET_PACKET_FILTER`, on the communications interface `interface`** (ECM 1.2
/// section 6.2.3): `filter` is a bitmap of the [`PACKET_FILTER_`](PACKET_FILTER_PROMISCUOUS)
/// bits, and the device accepts exactly the frames those bits name.
///
/// # Examples
///
/// A host that wants every frame sets the promiscuous bit:
/// ```
/// use universal_serial_bus_host::ethernet_device::{
///     PACKET_FILTER_PROMISCUOUS, set_ethernet_packet_filter,
/// };
///
/// assert_eq!(
///     set_ethernet_packet_filter(0, PACKET_FILTER_PROMISCUOUS).to_le_bytes(),
///     [0x21, 0x43, 1, 0, 0, 0, 0, 0]
/// );
/// ```
#[doc(alias = "SET_ETHERNET_PACKET_FILTER")]
pub const fn set_ethernet_packet_filter(interface: u8, filter: u16) -> SetupPacket {
    SetupPacket {
        request_type: RequestType::new(
            Direction::HostToDevice,
            RequestKind::Class,
            Recipient::Interface,
        ),
        request: SET_ETHERNET_PACKET_FILTER,
        value: filter,
        index: interface as u16,
        length: 0,
    }
}

/// **Why bytes are not an Ethernet notification.** Each names what broke the rule.
///
/// A later release may add a refusal, so a `match` on it ends in a wildcard arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum NotificationError {
    /// Not the length the notification has: eight bytes for `NETWORK_CONNECTION`, sixteen for
    /// `CONNECTION_SPEED_CHANGE`.
    #[non_exhaustive]
    WrongLength {
        /// How many bytes there were.
        received_bytes: usize,
        /// How many the notification holds.
        expected_bytes: usize,
    },
    /// A notification of another kind, or one whose `wValue` or `wLength` is not what ECM 1.2
    /// section 6.3 sets.
    NotThisNotification,
}

/// One line in lower case with no closing period, naming what broke the rule.
impl core::fmt::Display for NotificationError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::WrongLength {
                received_bytes,
                expected_bytes,
            } => write!(
                f,
                "a notification of {received_bytes} bytes, not {expected_bytes}"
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
                received_bytes => NotificationError::WrongLength {
                    received_bytes,
                    expected_bytes: NETWORK_CONNECTION_NOTIFICATION_BYTES,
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
    #[must_use]
    pub const fn interface(&self) -> u16 {
        self.interface
    }

    /// Whether the device reports its network connected.
    #[must_use]
    pub const fn is_connected(&self) -> bool {
        self.connected
    }
}

/// **A `CONNECTION_SPEED_CHANGE` notification** (ECM 1.2 section 6.3.2): the device reports the
/// new downlink and uplink rates of its link, in bits per second.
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
                received_bytes => NotificationError::WrongLength {
                    received_bytes,
                    expected_bytes: CONNECTION_SPEED_CHANGE_NOTIFICATION_BYTES,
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
    #[must_use]
    pub const fn interface(&self) -> u16 {
        self.interface
    }

    /// `DLBitRate`: the rate of the bulk `IN` direction, in bits per second.
    #[doc(alias = "DLBitRate")]
    #[must_use]
    pub const fn downlink_bits_per_second(&self) -> u32 {
        self.downlink_bits_per_second
    }

    /// `ULBitRate`: the rate of the bulk `OUT` direction, in bits per second.
    #[doc(alias = "ULBitRate")]
    #[must_use]
    pub const fn uplink_bits_per_second(&self) -> u32 {
        self.uplink_bits_per_second
    }
}

/// **Either notification of ECM 1.2 section 6.3.** A later release may read another, so a `match`
/// on it ends in a wildcard arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Notification {
    /// A `NETWORK_CONNECTION` notification.
    NetworkConnection(NetworkConnection),
    /// A `CONNECTION_SPEED_CHANGE` notification.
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
                ethernet.maximum_segment_size() == u16::from_le_bytes([bytes[36], bytes[37]]),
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
                ethernet.notification_maximum_packet_bytes() != 0
                    && ethernet.bulk_in_maximum_packet_bytes() != 0
                    && ethernet.bulk_out_maximum_packet_bytes() != 0,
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
                ethernet.maximum_segment_size() == u16::from_le_bytes([bytes[44], bytes[45]]),
                "wMaxSegmentSize"
            );
            assert!(
                ethernet.ncm_version_binary_coded_decimal()
                    == Some(u16::from_le_bytes([bytes[52], bytes[53]])),
                "bcdNcmVersion"
            );
            assert!(
                ethernet.ncm_network_capabilities() == Some(bytes[54]),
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
                ethernet.notification_maximum_packet_bytes() != 0
                    && ethernet.bulk_in_maximum_packet_bytes() != 0
                    && ethernet.bulk_out_maximum_packet_bytes() != 0,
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
            Ok(_) => {}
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
}
