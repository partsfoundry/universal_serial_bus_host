//! **The hub, a device class module** (USB 2.0 chapter 11: sections 11.12.4, 11.23 and 11.24).
//!
//! A hub is a device of class 9 whose ports other devices plug into. A host learns how many ports
//! it has from the hub descriptor ([`HubDescriptor`]), powers and resets each port with the class
//! requests [`set_port_power`] and [`set_port_reset`], and reads each port's state with
//! [`get_port_status`] ([`PortStatus`]). It does not poll every port: the hub's one interrupt `IN`
//! endpoint, the status change endpoint, sends a bitmap of the ports whose state changed
//! ([`HubDescriptor::status_changes`]), and the host reads only those. Each change bit stays set
//! until the host clears it with [`clear_port_change`] or [`clear_hub_change`], so every change is
//! read once and acknowledged once.
//!
//! A device found behind a port is enumerated the way any device is: after the port is reset and
//! enabled, the device answers at address 0, and the host follows the plan of
//! [`crate::enumeration`] at the speed [`PortStatus::speed`] names. This module holds only what
//! chapter 11 adds, including the timing that brings a port to that point. [`power_on_all_ports`]
//! powers the ports. [`PortConnection`] takes one port from a connection through the debounce, the
//! reset and the reset recovery, and names each request and each wait for the host to carry out.
//!
//! Every byte this module parses came from a hub a stranger plugged in, so each parser checks the
//! length before it reads and refuses with an error that names what was wrong. The error is a
//! [`HubError`] for the configuration and the hub descriptor, a [`StatusReplyError`] for a
//! `GET_STATUS` reply and a [`StatusChangeBitmapError`] for the status change bitmap. Bits the
//! specification reserves are refused too, rather than read as something they are not.

//! # What this module leaves out
//!
//! The USB 3 hub descriptor (type 0x2a, USB 3.2 section 10.15.2.1) and the USB 3 port status layout
//! differ from the USB 2.0 ones, so each has its own parser: [`SuperSpeedHubDescriptor`] and
//! [`SuperSpeedPortStatus`]. [`HubDescriptor::parse`] refuses the USB 3 descriptor as
//! [`HubError::SuperSpeedHub`].

//! # Transaction translators
//!
//! A high-speed hub carries a full-speed or low-speed device's traffic through a transaction
//! translator (TT). [`Hub::protocol`] says how many translators the hub offers,
//! [`HubDescriptor::transaction_translator_think_time_bit_times`] how long each needs between
//! transactions, and [`PortStatus::speed`] which devices need one. A hub with one translator per
//! port offers it at an alternate setting with protocol 2, and
//! [`select_multiple_transaction_translators`] builds the `SET_INTERFACE` that selects it.
//!
//! Three requests keep a translator working. [`clear_transaction_translator_buffer`] clears the buffer of one bulk or
//! control endpoint after a split transaction failed, before the host retries it or clears the
//! endpoint's halt (USB 2.0 section 11.17.5). [`reset_transaction_translator`] returns the whole translator to the
//! state it had just after the hub was configured, when clearing one buffer is not enough (section
//! 11.24.2.9). [`get_transaction_translator_state`] reads the translator's internal state for debugging, after the host
//! stopped it with `STOP_TT` (sections 11.24.2.8 and 11.24.2.11). This module builds no `STOP_TT`,
//! and it does not schedule split transactions; the host controller does.
//!
//! Power budgeting is the host's, and so is keeping time: [`PortConnection`] says how long to
//! wait, and the host waits.

use core::num::NonZeroU8;

use crate::descriptor::{
    ConfigurationWalk, DescriptorError, Speed, TransferType, WalkedDescriptor,
};
use crate::device_state::MAXIMUM_BUS_ADDRESS;
use crate::request::{
    CLEAR_FEATURE, Direction, GET_DESCRIPTOR, GET_STATUS, Recipient, RequestKind, RequestType,
    SET_FEATURE, SetupPacket,
};

/// The hub class code (USB 2.0 section 11.23.1): `bDeviceClass` of a hub's device descriptor and
/// `bInterfaceClass` of its interface.
pub const CLASS_HUB: u8 = 9;
/// The hub's interface subclass (USB 2.0 section 11.23.1). Chapter 11 defines no other.
pub const SUBCLASS_HUB: u8 = 0;
/// The protocol of a full-speed hub (USB 2.0 section 11.23.1), which has no transaction
/// translator.
pub const PROTOCOL_FULL_SPEED_HUB: u8 = 0;
/// The protocol of a high-speed hub with one transaction translator shared by all its ports (USB
/// 2.0 section 11.23.1).
#[doc(alias = "single TT")]
pub const PROTOCOL_SINGLE_TRANSACTION_TRANSLATOR: u8 = 1;
/// The protocol of a high-speed hub with one transaction translator per port (USB 2.0 section
/// 11.23.1), offered at alternate setting 1 of its interface.
#[doc(alias = "multiple TT")]
pub const PROTOCOL_MULTIPLE_TRANSACTION_TRANSLATORS: u8 = 2;

/// `bDescriptorType` of the hub descriptor (USB 2.0 Table 11-13).
pub const HUB_DESCRIPTOR_TYPE: u8 = 0x29;
/// `bDescriptorType` of the USB 3 hub descriptor (USB 3.2 section 10.15.2.1), which
/// [`HubDescriptor::parse`] refuses as [`HubError::SuperSpeedHub`].
pub const SUPER_SPEED_HUB_DESCRIPTOR_TYPE: u8 = 0x2a;
/// How many bytes of the hub descriptor come before its first bitmap (USB 2.0 Table 11-13):
/// `bDescLength`, `bDescriptorType`, `bNbrPorts`, `wHubCharacteristics`, `bPwrOn2PwrGood` and
/// `bHubContrCurrent`.
pub const HUB_DESCRIPTOR_HEADER_BYTES: usize = 7;
/// The most bytes a hub descriptor can hold (USB 2.0 Table 11-13): the header, then two bitmaps
/// of 32 bytes each for a hub of 255 ports. A host that asks for this many with
/// [`get_hub_descriptor`] gets the whole descriptor of any hub in one request.
pub const MAXIMUM_HUB_DESCRIPTOR_BYTES: u16 = 7 + 32 + 32;
/// How many bytes the USB 3 hub descriptor holds (USB 3.2 section 10.15.2.1): the USB 2.0
/// header, then `bHubHdrDecLat`, `wHubDelay` and a two-byte `DeviceRemovable` bitmap.
pub const SUPER_SPEED_HUB_DESCRIPTOR_BYTES: usize = 12;
/// The most ports a USB 3 hub descriptor can describe: the two `DeviceRemovable` bytes hold a
/// reserved bit and one bit for each port (USB 3.2 section 10.15.2.1).
pub const MAXIMUM_SUPER_SPEED_PORTS: u8 = 15;
/// How many bytes a hub's or a port's `GET_STATUS` reply holds (USB 2.0 sections 11.24.2.6 and
/// 11.24.2.7): the status word, then the change word.
pub const STATUS_REPLY_BYTES: usize = 4;

/// The class request `CLEAR_TT_BUFFER` (USB 2.0 Table 11-16, section 11.24.2.3), which
/// [`clear_transaction_translator_buffer`] builds.
#[doc(alias = "CLEAR_TT_BUFFER")]
pub const CLEAR_TRANSACTION_TRANSLATOR_BUFFER: u8 = 8;
/// The class request `RESET_TT` (USB 2.0 Table 11-16, section 11.24.2.9), which [`reset_transaction_translator`]
/// builds.
#[doc(alias = "RESET_TT")]
pub const RESET_TRANSACTION_TRANSLATOR: u8 = 9;
/// The class request `GET_TT_STATE` (USB 2.0 Table 11-16, section 11.24.2.8), which
/// [`get_transaction_translator_state`] builds.
#[doc(alias = "GET_TT_STATE")]
pub const GET_TRANSACTION_TRANSLATOR_STATE: u8 = 10;
/// The class request `STOP_TT` (USB 2.0 Table 11-16, section 11.24.2.11). No function here builds
/// it.
#[doc(alias = "STOP_TT")]
pub const STOP_TRANSACTION_TRANSLATOR: u8 = 11;
/// The class request `SET_HUB_DEPTH` (USB 3.2 section 10.16.2.9), which [`set_hub_depth`] builds
/// for a USB 3 hub.
#[doc(alias = "HUB_SET_DEPTH")]
pub const SET_HUB_DEPTH: u8 = 12;

/// The deepest a hub sits: five hubs at most are between a host and a device, and the one on the
/// root port is at depth 0.
const MAXIMUM_HUB_DEPTH: u8 = 4;

/// `wPortStatus` bit 0, Current Connect Status (USB 2.0 Table 11-21).
const PORT_CONNECTION: u16 = 1 << 0;
/// `wPortStatus` bit 1, Port Enabled/Disabled (USB 2.0 Table 11-21).
const PORT_ENABLE: u16 = 1 << 1;
/// `wPortStatus` bit 2, Suspend (USB 2.0 Table 11-21).
const PORT_SUSPEND: u16 = 1 << 2;
/// `wPortStatus` bit 3, Over-current (USB 2.0 Table 11-21).
const PORT_OVER_CURRENT: u16 = 1 << 3;
/// `wPortStatus` bit 4, Reset (USB 2.0 Table 11-21).
const PORT_RESET: u16 = 1 << 4;
/// `wPortStatus` bit 8, Port Power (USB 2.0 Table 11-21).
const PORT_POWER: u16 = 1 << 8;
/// `wPortStatus` bit 9, Low-Speed Device Attached (USB 2.0 Table 11-21).
const PORT_LOW_SPEED: u16 = 1 << 9;
/// `wPortStatus` bit 10, High-speed Device Attached (USB 2.0 Table 11-21).
const PORT_HIGH_SPEED: u16 = 1 << 10;
/// `wPortStatus` bit 11, Port Test Mode (USB 2.0 Table 11-21).
const PORT_TEST: u16 = 1 << 11;
/// `wPortStatus` bit 12, Port Indicator Control (USB 2.0 Table 11-21).
const PORT_INDICATOR: u16 = 1 << 12;
/// The `wPortStatus` bits USB 2.0 Table 11-21 defines: 0 to 4 and 8 to 12. Bits 5 to 7 and 13 to
/// 15 are reserved.
const PORT_STATUS_DEFINED: u16 = 0x1f1f;
/// The `wPortChange` bits USB 2.0 Table 11-22 defines: 0 to 4. Bits 5 to 15 are reserved.
const PORT_CHANGE_DEFINED: u16 = 0x001f;
/// The `wHubStatus` bits USB 2.0 Table 11-19 defines, Local Power Source (bit 0) and Over-current
/// (bit 1), and the `wHubChange` bits of Table 11-20, which sit at the same places. The rest are
/// reserved.
const HUB_STATUS_DEFINED: u16 = 0x0003;

/// `wPortStatus` bits 8:5, the USB 3 link state (USB 3.2 Table 10-13).
const SUPER_SPEED_PORT_LINK_STATE: u16 = 0x01e0;
/// `wPortStatus` bit 9, Port Power of a USB 3 hub (USB 3.2 Table 10-13).
const SUPER_SPEED_PORT_POWER: u16 = 1 << 9;
/// The `wPortStatus` mask of a USB 3 port (USB 3.2 Table 10-13): connection, enable, over-current
/// and reset at bits 0, 1, 3 and 4, the four link-state bits and power at bit 9. Bit 2, the USB
/// 2.0 suspend bit, is reserved for a USB 3 port, and so are bits 13 to 15. Bits 12:10 are
/// `PORT_SPEED`, whose one defined value is 0, so the mask leaves them out and a reply that sets
/// one is refused as well.
const SUPER_SPEED_PORT_STATUS_DEFINED: u16 = 0x03fb;
/// The `wPortChange` mask of a USB 3 port (USB 3.2 Table 10-14): connection, over-current, reset,
/// the warm-reset change, the link-state change and the configuration error. Bits 1 and 2, the
/// USB 2.0 enable and suspend changes, are reserved for a USB 3 port, as are bits 8 to 15.
const SUPER_SPEED_PORT_CHANGE_DEFINED: u16 = 0x00f9;
/// The feature selector `PORT_LINK_STATE` (USB 3.2 Table 10-9), whose value goes in the high byte
/// of `wIndex`.
const PORT_LINK_STATE_SELECTOR: u16 = 5;
/// The feature selector `BH_PORT_RESET`, the warm reset (USB 3.2 Table 10-9). The hub clears it
/// when the reset ends.
const WARM_PORT_RESET_SELECTOR: u16 = 28;

/// **Why a configuration offered no usable hub, or a hub's descriptor was refused**, from
/// [`find_hub`] and [`HubDescriptor::parse`]. Each names the fact a person at the bench needs,
/// because "the devices behind the hub do not work" is the report a driver would otherwise produce
/// for all of them. A refused status reply is a [`StatusReplyError`], and a refused status change
/// bitmap a [`StatusChangeBitmapError`]: each entry point refuses only with what it can return.
/// OpenBSD's hub driver meets the three apart too (`sys/dev/usb/uhub.c`): the descriptor once in
/// `uhub_attach`, the bitmap in `uhub_intr`, and each port's status reply in `uhub_explore` and
/// again in `uhub_port_connect`.
///
/// A later release may add a refusal, or a field to one, so a `match` on it ends in a wildcard
/// arm and a pattern on a variant's fields ends in `..`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum HubError {
    /// The configuration, or the hub descriptor, was refused as a chapter 9 descriptor: too short
    /// for its layout ([`DescriptorError::Truncated`]), or not a hub descriptor
    /// ([`DescriptorError::NotThatDescriptor`]).
    Descriptor(DescriptorError),
    /// The descriptor is the USB 3 hub descriptor (type 0x2a), which [`SuperSpeedHubDescriptor`]
    /// reads and [`HubDescriptor::parse`] refuses.
    SuperSpeedHub,
    /// The hub descriptor declares zero ports. No hub has none.
    NoPorts,
    /// The USB 3 hub descriptor declares more ports than its two-byte `DeviceRemovable`
    /// bitmap has bits for.
    #[non_exhaustive]
    SuperSpeedPortsPastMaximum {
        /// How many ports the hub declares.
        ports: u8,
    },
    /// The configuration has no interface of class 9, subclass 0 at alternate setting 0.
    NoHub,
    /// The hub interface has no interrupt `IN` endpoint that can carry a bitmap, so the hub
    /// cannot report a change.
    #[non_exhaustive]
    NoInterruptIn {
        /// The interface that had none.
        interface: u8,
    },
}

impl From<DescriptorError> for HubError {
    /// The chapter 9 refusal, as [`HubError::Descriptor`].
    fn from(refusal: DescriptorError) -> HubError {
        HubError::Descriptor(refusal)
    }
}

/// One line in lower case with no closing period, naming the field a variant carries, so a caller
/// can print the refusal on its own or after its own context. A chapter 9 refusal prints as its
/// [`DescriptorError`] does.
impl core::fmt::Display for HubError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Descriptor(refusal) => refusal.fmt(f),
            Self::SuperSpeedHub => {
                f.write_str("a USB 3 hub descriptor, read by SuperSpeedHubDescriptor")
            }
            Self::NoPorts => f.write_str("hub descriptor declares no ports"),
            Self::SuperSpeedPortsPastMaximum { ports } => write!(
                f,
                "a USB 3 hub descriptor declares {ports} ports, past the bitmap's {MAXIMUM_SUPER_SPEED_PORTS}"
            ),
            Self::NoHub => f.write_str("no hub interface in the configuration"),
            Self::NoInterruptIn { interface } => {
                write!(f, "hub interface {interface} has no interrupt in endpoint")
            }
        }
    }
}

/// A chapter 9 refusal prints as its own refusal, so `source` is `None` for every variant and the
/// message is not printed twice.
impl core::error::Error for HubError {}

/// **Why a hub's or a port's `GET_STATUS` reply was refused**, from [`PortStatus::parse`] and
/// [`HubStatus::parse`].
///
/// A later release may add a refusal, or a field to one, so a `match` on it ends in a wildcard
/// arm and a pattern on a variant's fields ends in `..`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum StatusReplyError {
    /// The reply is shorter than its four bytes.
    #[non_exhaustive]
    Truncated {
        /// How many bytes arrived.
        received_length_bytes: usize,
    },
    /// The reply sets a bit the specification reserves, in the status word, the change word or
    /// both. Both words are given as the hub sent them.
    #[non_exhaustive]
    ReservedBits {
        /// The first word of the reply, `wHubStatus` or `wPortStatus`.
        status_word: u16,
        /// The second word of the reply, `wHubChange` or `wPortChange`.
        change_word: u16,
    },
    /// A USB 3 port's `wPortStatus` holds a reserved link state: 12, 13 or 14 (USB 3.2 Table 10-13).
    #[non_exhaustive]
    ReservedLinkState {
        /// The link state as the status word's bits 8:5 held it.
        link_state: u8,
    },
}

/// One line in lower case with no closing period, naming the fields a variant carries.
impl core::fmt::Display for StatusReplyError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Truncated {
                received_length_bytes,
            } => write!(
                f,
                "status reply of {received_length_bytes} bytes is shorter than its four bytes"
            ),
            Self::ReservedBits {
                status_word,
                change_word,
            } => write!(
                f,
                "status reply sets reserved bits: status {status_word:#06x}, change {change_word:#06x}"
            ),
            Self::ReservedLinkState { link_state } => {
                write!(f, "status reply sets reserved link state {link_state}")
            }
        }
    }
}

/// Neither variant wraps another refusal, so `source` is `None`.
impl core::error::Error for StatusReplyError {}

/// **Why a status change bitmap was refused**, from [`HubDescriptor::status_changes`].
///
/// A later release may add a refusal, or a field to one, so a `match` on it ends in a wildcard
/// arm and a pattern on a variant's fields ends in `..`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum StatusChangeBitmapError {
    /// The bitmap holds fewer bytes than one bit for the hub and one for each port needs.
    #[non_exhaustive]
    Truncated {
        /// How many bytes arrived.
        received_length_bytes: usize,
        /// How many the hub's port count needs.
        bitmap_size_bytes: usize,
    },
    /// The bitmap sets a bit past the hub's last port, naming a port the hub does not have.
    #[non_exhaustive]
    PortPastCount {
        /// The port the bit names.
        port: u8,
        /// How many ports the hub descriptor declares.
        ports: u8,
    },
}

/// One line in lower case with no closing period, naming the field a variant carries.
impl core::fmt::Display for StatusChangeBitmapError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Truncated {
                received_length_bytes,
                bitmap_size_bytes,
            } => write!(
                f,
                "status change bitmap of {received_length_bytes} bytes is shorter than the \
                 {bitmap_size_bytes} bytes its ports need"
            ),
            Self::PortPastCount { port, ports } => write!(
                f,
                "status change bitmap names port {port} of a hub with {ports} ports"
            ),
        }
    }
}

/// Neither variant wraps another refusal, so `source` is `None`.
impl core::error::Error for StatusChangeBitmapError {}

/// **A hub, and where its status changes arrive.** Everything the driver needs to configure the
/// hub and the host controller's endpoint. Only [`find_hub`] builds one, so every value describes
/// an endpoint a device sent, and
/// its fields are private, each read through a method of the same name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct Hub {
    /// The `bConfigurationValue` to select with `SET_CONFIGURATION`.
    configuration: u8,
    /// The hub interface's number.
    interface: u8,
    /// `bInterfaceProtocol` at alternate setting 0: [`PROTOCOL_FULL_SPEED_HUB`] or
    /// [`PROTOCOL_SINGLE_TRANSACTION_TRANSLATOR`]. A hub with a translator per port offers
    /// [`PROTOCOL_MULTIPLE_TRANSACTION_TRANSLATORS`] at another alternate setting, which
    /// [`select_multiple_transaction_translators`] selects.
    protocol: u8,
    /// The status change endpoint's number and direction (`0x81` for endpoint 1 `IN`). The
    /// reserved bits 6:4 of `bEndpointAddress` are cleared.
    endpoint: u8,
    /// The endpoint's packet size in bytes (`wMaxPacketSize` bits 10:0); at least 1.
    maximum_packet_size_bytes: u16,
    /// `bInterval` as the device sent it.
    interval: u8,
}

impl Hub {
    /// The `bConfigurationValue` to select with `SET_CONFIGURATION`.
    #[must_use]
    pub const fn configuration(&self) -> u8 {
        self.configuration
    }

    /// The hub interface's number.
    #[must_use]
    pub const fn interface(&self) -> u8 {
        self.interface
    }

    /// `bInterfaceProtocol` at alternate setting 0: [`PROTOCOL_FULL_SPEED_HUB`] or
    /// [`PROTOCOL_SINGLE_TRANSACTION_TRANSLATOR`]. A hub with a translator per port offers
    /// [`PROTOCOL_MULTIPLE_TRANSACTION_TRANSLATORS`] at another alternate setting, which
    /// [`select_multiple_transaction_translators`] selects.
    #[must_use]
    pub const fn protocol(&self) -> u8 {
        self.protocol
    }

    /// The status change endpoint's number and direction (`0x81` for endpoint 1 `IN`). The
    /// reserved bits 6:4 of `bEndpointAddress` are cleared.
    #[must_use]
    pub const fn endpoint(&self) -> u8 {
        self.endpoint
    }

    /// The endpoint's packet size in bytes (`wMaxPacketSize` bits 10:0); at least 1.
    #[must_use]
    pub const fn maximum_packet_size_bytes(&self) -> u16 {
        self.maximum_packet_size_bytes
    }

    /// `bInterval` as the device sent it.
    #[must_use]
    pub const fn interval(&self) -> u8 {
        self.interval
    }
}

/// **Find the hub's status change endpoint in a configuration** (USB 2.0 section 11.12.1): the
/// first endpoint, in the order the device sent them, that is interrupt `IN`, numbered above 0, at
/// least one byte wide, and beneath an interface of class 9, subclass 0 at alternate setting 0.
/// The walk is [`ConfigurationWalk`], and the match answers at the first such endpoint.
///
/// # Errors
///
/// [`HubError::Descriptor`] for what [`ConfigurationWalk`] refuses before the endpoint is found.
/// With none found: [`HubError::NoInterruptIn`] if a hub interface came first, else
/// [`HubError::NoHub`].
///
/// # Examples
///
/// The configuration of QEMU's `usb-hub`, as it sent it:
///
/// ```
/// use universal_serial_bus_host::hub::{HubError, find_hub};
///
/// # fn main() -> Result<(), HubError> {
/// let configuration = [
///     9, 2, 25, 0, 1, 1, 0, 0xe0, 0, // configuration 1, 25 bytes, one interface
///     9, 4, 0, 0, 1, 9, 0, 0, 0, // interface 0: hub, one endpoint
///     7, 5, 0x81, 3, 2, 0, 0xff, // endpoint 1 `IN`, interrupt, 2 bytes, every 255 frames
/// ];
/// let hub = find_hub(&configuration)?;
/// assert_eq!((hub.configuration(), hub.interface(), hub.endpoint()), (1, 0, 0x81));
/// assert_eq!((hub.maximum_packet_size_bytes(), hub.interval()), (2, 0xff));
/// # Ok(())
/// # }
/// ```
pub fn find_hub(configuration: &[u8]) -> Result<Hub, HubError> {
    let walk = ConfigurationWalk::new(configuration)?;
    let header = walk.header();
    let mut first_hub_interface: Option<u8> = None;
    for descriptor in walk {
        match descriptor? {
            WalkedDescriptor::Interface(interface) if is_hub(&interface) => {
                first_hub_interface = first_hub_interface.or(Some(interface.number()));
            }
            WalkedDescriptor::Endpoint {
                interface_descriptor: interface,
                endpoint_descriptor: endpoint,
                ..
            } if is_hub(&interface)
                && endpoint.transfer_type() == TransferType::Interrupt
                && endpoint.direction() == Direction::DeviceToHost
                && endpoint.number() != 0
                && endpoint.maximum_packet_size_bytes() != 0 =>
            {
                return Ok(Hub {
                    configuration: header.value(),
                    interface: interface.number(),
                    protocol: interface.protocol(),
                    endpoint: endpoint.number_and_direction(),
                    maximum_packet_size_bytes: endpoint.maximum_packet_size_bytes(),
                    interval: endpoint.interval(),
                });
            }
            _ => {}
        }
    }
    match first_hub_interface {
        Some(interface) => Err(HubError::NoInterruptIn { interface }),
        None => Err(HubError::NoHub),
    }
}

/// Whether `interface` is a hub interface at alternate setting 0, the one `SET_CONFIGURATION`
/// selects.
fn is_hub(interface: &crate::descriptor::InterfaceDescriptor) -> bool {
    interface.alternate_setting() == 0 && is_hub_interface(interface)
}

/// Whether `interface` is a hub interface at any alternate setting, such as the one with a
/// translator per port.
fn is_hub_interface(interface: &crate::descriptor::InterfaceDescriptor) -> bool {
    interface.class() == CLASS_HUB && interface.subclass() == SUBCLASS_HUB
}

/// Read the two little-endian words of a `GET_STATUS` reply and refuse reserved bits.
fn status_words(
    bytes: &[u8],
    defined_status: u16,
    defined_change: u16,
) -> Result<(u16, u16), StatusReplyError> {
    if bytes.len() < STATUS_REPLY_BYTES {
        return Err(StatusReplyError::Truncated {
            received_length_bytes: bytes.len(),
        });
    }
    let status_word = u16::from_le_bytes([bytes[0], bytes[1]]);
    let change_word = u16::from_le_bytes([bytes[2], bytes[3]]);
    if status_word & !defined_status != 0 || change_word & !defined_change != 0 {
        return Err(StatusReplyError::ReservedBits {
            status_word,
            change_word,
        });
    }
    Ok((status_word, change_word))
}

/// **A change bit of a port** (USB 2.0 Table 11-22): each stays set until the host clears it with
/// [`clear_port_change`]. A later release may add a change, such as `C_PORT_L1` from the Link
/// Power Management addendum to USB 2.0, so a `match` on it ends in a wildcard arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum PortChange {
    /// `C_PORT_CONNECTION`, bit 0: a device was plugged in or unplugged.
    Connection,
    /// `C_PORT_ENABLE`, bit 1: the hub disabled the port because of an error on it (USB 2.0
    /// section 11.24.2.7.2.2). Enabling a port, or disabling it with [`clear_port_enable`], does
    /// not report this.
    Enable,
    /// `C_PORT_SUSPEND`, bit 2: the device finished resuming.
    Suspend,
    /// `C_PORT_OVER_CURRENT`, bit 3: the port's over-current state changed.
    OverCurrent,
    /// `C_PORT_RESET`, bit 4: the port finished its reset.
    Reset,
}

impl PortChange {
    /// Every change this release reads, in bit order, for [`PortStatus::changes`].
    pub(crate) const DEFINED: [PortChange; 5] = [
        PortChange::Connection,
        PortChange::Enable,
        PortChange::Suspend,
        PortChange::OverCurrent,
        PortChange::Reset,
    ];

    /// The change's bit in `wPortChange` (USB 2.0 Table 11-22).
    const fn bit(self) -> u16 {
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
    const fn selector(self) -> u16 {
        match self {
            PortChange::Connection => 16,
            PortChange::Enable => 17,
            PortChange::Suspend => 18,
            PortChange::OverCurrent => 19,
            PortChange::Reset => 20,
        }
    }
}

/// **A port's status and changes**, the reply to [`get_port_status`] (USB 2.0 section 11.24.2.7,
/// Tables 11-21 and 11-22). Only [`PortStatus::parse`] builds one, so no reserved bit is set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PortStatus {
    /// `wPortStatus`.
    status: u16,
    /// `wPortChange`.
    change: u16,
}

impl PortStatus {
    /// Parse the four bytes of a `GET_STATUS` reply for a port. A longer buffer is accepted and
    /// its tail ignored.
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
    /// use universal_serial_bus_host::hub::{PortChange, PortStatus, StatusReplyError};
    ///
    /// # fn main() -> Result<(), StatusReplyError> {
    /// let port = PortStatus::parse(&[0x01, 0x01, 0x01, 0x00])?;
    /// assert!(port.is_connected() && port.is_powered() && !port.is_enabled());
    /// assert!(port.has_changed(PortChange::Connection));
    /// # Ok(())
    /// # }
    /// ```
    pub fn parse(bytes: &[u8]) -> Result<PortStatus, StatusReplyError> {
        let (status, change) = status_words(bytes, PORT_STATUS_DEFINED, PORT_CHANGE_DEFINED)?;
        Ok(PortStatus { status, change })
    }

    /// Whether a device is plugged into the port (Current Connect Status, bit 0).
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::hub::PortStatus;
    ///
    /// assert!(PortStatus::parse(&[0x01, 0x01, 0, 0]).unwrap().is_connected());
    /// ```
    pub const fn is_connected(&self) -> bool {
        self.status & PORT_CONNECTION != 0
    }

    /// Whether the port is enabled and carries traffic (bit 1). Only a reset enables a port.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::hub::PortStatus;
    ///
    /// assert!(PortStatus::parse(&[0x03, 0x01, 0, 0]).unwrap().is_enabled());
    /// ```
    pub const fn is_enabled(&self) -> bool {
        self.status & PORT_ENABLE != 0
    }

    /// Whether the port is suspended, or resuming (bit 2).
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::hub::PortStatus;
    ///
    /// assert!(PortStatus::parse(&[0x07, 0x01, 0, 0]).unwrap().is_suspended());
    /// ```
    pub const fn is_suspended(&self) -> bool {
        self.status & PORT_SUSPEND != 0
    }

    /// Whether the port is over its current limit (bit 3). A hub that reports over-current only
    /// globally leaves it clear.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::hub::PortStatus;
    ///
    /// assert!(PortStatus::parse(&[0x08, 0x00, 0, 0]).unwrap().is_over_current());
    /// ```
    pub const fn is_over_current(&self) -> bool {
        self.status & PORT_OVER_CURRENT != 0
    }

    /// Whether the port is being reset (bit 4). The bit clears, and [`PortChange::Reset`] is set,
    /// when the reset finishes.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::hub::PortStatus;
    ///
    /// assert!(PortStatus::parse(&[0x11, 0x01, 0, 0]).unwrap().is_resetting());
    /// ```
    pub const fn is_resetting(&self) -> bool {
        self.status & PORT_RESET != 0
    }

    /// Whether the port is powered (Port Power, bit 8). A hub without power switching reports
    /// every port powered.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::hub::PortStatus;
    ///
    /// assert!(PortStatus::parse(&[0x00, 0x01, 0, 0]).unwrap().is_powered());
    /// ```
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
    /// use universal_serial_bus_host::hub::PortStatus;
    ///
    /// assert_eq!(PortStatus::parse(&[0x03, 0x01, 0, 0]).unwrap().speed(), Some(Speed::Full));
    /// assert_eq!(PortStatus::parse(&[0x03, 0x03, 0, 0]).unwrap().speed(), Some(Speed::Low));
    /// assert_eq!(PortStatus::parse(&[0x03, 0x05, 0, 0]).unwrap().speed(), Some(Speed::High));
    /// assert_eq!(PortStatus::parse(&[0x00, 0x01, 0, 0]).unwrap().speed(), None);
    /// ```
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
    /// use universal_serial_bus_host::hub::PortStatus;
    ///
    /// assert!(PortStatus::parse(&[0x00, 0x09, 0, 0]).unwrap().is_in_test_mode());
    /// ```
    pub const fn is_in_test_mode(&self) -> bool {
        self.status & PORT_TEST != 0
    }

    /// Whether the host sets the port's indicator light, rather than the hub showing its default
    /// colors (Port Indicator Control, bit 12).
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::hub::PortStatus;
    ///
    /// assert!(PortStatus::parse(&[0x00, 0x11, 0, 0]).unwrap().is_indicator_set_by_host());
    /// ```
    pub const fn is_indicator_set_by_host(&self) -> bool {
        self.status & PORT_INDICATOR != 0
    }

    /// Whether `change` is set in `wPortChange`.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::hub::{PortChange, PortStatus};
    ///
    /// let port = PortStatus::parse(&[0x03, 0x01, 0x12, 0x00]).unwrap();
    /// assert!(port.has_changed(PortChange::Reset));
    /// assert!(!port.has_changed(PortChange::Connection));
    /// ```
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
    /// use universal_serial_bus_host::hub::{PortChange, PortStatus};
    ///
    /// let port = PortStatus::parse(&[0x00, 0x01, 0x03, 0x00]).unwrap();
    /// let mut changes = port.changes();
    /// assert_eq!(changes.next(), Some(PortChange::Connection));
    /// assert_eq!(changes.next(), Some(PortChange::Enable));
    /// assert_eq!(changes.next(), None);
    /// ```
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
    /// use universal_serial_bus_host::hub::PortStatus;
    ///
    /// assert_eq!(PortStatus::parse(&[0x03, 0x01, 0x10, 0x00]).unwrap().status_word(), 0x0103);
    /// ```
    #[doc(alias = "wPortStatus")]
    pub const fn status_word(&self) -> u16 {
        self.status
    }

    /// The whole change word, `wPortChange`, as the hub sent it. No reserved bit is set.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::hub::PortStatus;
    ///
    /// assert_eq!(PortStatus::parse(&[0x03, 0x01, 0x10, 0x00]).unwrap().change_word(), 0x0010);
    /// ```
    #[doc(alias = "wPortChange")]
    pub const fn change_word(&self) -> u16 {
        self.change
    }
}

/// **A change bit of the hub itself** (USB 2.0 Table 11-20): each stays set until the host clears
/// it with [`clear_hub_change`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HubChange {
    /// `C_HUB_LOCAL_POWER`, bit 0: the hub's local power supply came or went.
    LocalPower,
    /// `C_HUB_OVER_CURRENT`, bit 1: the hub's over-current state changed.
    OverCurrent,
}

impl HubChange {
    /// The change's bit in `wHubChange` (USB 2.0 Table 11-20), and the feature selector that
    /// clears it (Table 11-17): 0 and 1, the same numbers.
    const fn selector(self) -> u16 {
        self as u16
    }
}

/// **The hub's own status and changes**, the reply to [`get_hub_status`] (USB 2.0 section
/// 11.24.2.6, Tables 11-19 and 11-20). Only [`HubStatus::parse`] builds one, so no reserved bit is
/// set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HubStatus {
    /// `wHubStatus`.
    status: u16,
    /// `wHubChange`.
    change: u16,
}

impl HubStatus {
    /// Parse the four bytes of a `GET_STATUS` reply for the hub. A longer buffer is accepted and
    /// its tail ignored.
    ///
    /// # Errors
    ///
    /// [`StatusReplyError::Truncated`] when `bytes` holds fewer than [`STATUS_REPLY_BYTES`] bytes,
    /// and [`StatusReplyError::ReservedBits`] when either word sets a bit above 1.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::hub::{HubStatus, StatusReplyError};
    ///
    /// # fn main() -> Result<(), StatusReplyError> {
    /// let hub = HubStatus::parse(&[0, 0, 0, 0])?; // QEMU's `usb-hub`, all quiet
    /// assert!(!hub.is_local_power_lost() && !hub.is_over_current());
    /// # Ok(())
    /// # }
    /// ```
    pub fn parse(bytes: &[u8]) -> Result<HubStatus, StatusReplyError> {
        let (status, change) = status_words(bytes, HUB_STATUS_DEFINED, HUB_STATUS_DEFINED)?;
        Ok(HubStatus { status, change })
    }

    /// Whether the hub's local power supply is lost (Local Power Source, bit 0). A hub that draws
    /// its power from the bus always reports it clear.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::hub::HubStatus;
    ///
    /// assert!(HubStatus::parse(&[0x01, 0, 0x01, 0]).unwrap().is_local_power_lost());
    /// ```
    pub const fn is_local_power_lost(&self) -> bool {
        self.status & 0x1 != 0
    }

    /// Whether the hub as a whole is over its current limit (Over-current, bit 1).
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::hub::HubStatus;
    ///
    /// assert!(HubStatus::parse(&[0x02, 0, 0, 0]).unwrap().is_over_current());
    /// ```
    pub const fn is_over_current(&self) -> bool {
        self.status & 0x2 != 0
    }

    /// Whether `change` is set in `wHubChange`.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::hub::{HubChange, HubStatus};
    ///
    /// let hub = HubStatus::parse(&[0x02, 0, 0x02, 0]).unwrap();
    /// assert!(hub.has_changed(HubChange::OverCurrent));
    /// assert!(!hub.has_changed(HubChange::LocalPower));
    /// ```
    pub const fn has_changed(&self, change: HubChange) -> bool {
        self.change & (1 << change.selector()) != 0
    }

    /// The whole status word, `wHubStatus`, as the hub sent it. No reserved bit is set.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::hub::HubStatus;
    ///
    /// assert_eq!(HubStatus::parse(&[0x02, 0x00, 0x01, 0x00]).unwrap().status_word(), 0x0002);
    /// ```
    #[doc(alias = "wHubStatus")]
    pub const fn status_word(&self) -> u16 {
        self.status
    }

    /// The whole change word, `wHubChange`, as the hub sent it. No reserved bit is set.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::hub::HubStatus;
    ///
    /// assert_eq!(HubStatus::parse(&[0x02, 0x00, 0x01, 0x00]).unwrap().change_word(), 0x0001);
    /// ```
    #[doc(alias = "wHubChange")]
    pub const fn change_word(&self) -> u16 {
        self.change
    }
}

/// The feature selector `PORT_ENABLE` (USB 2.0 Table 11-17), which a host only clears: a reset
/// enables a port.
const PORT_ENABLE_SELECTOR: u16 = 1;
/// The feature selector `PORT_SUSPEND` (USB 2.0 Table 11-17).
const PORT_SUSPEND_SELECTOR: u16 = 2;
/// The feature selector `PORT_RESET` (USB 2.0 Table 11-17), which a host only sets: the hub clears
/// it when the reset ends.
const PORT_RESET_SELECTOR: u16 = 4;
/// The feature selector `PORT_POWER` (USB 2.0 Table 11-17).
const PORT_POWER_SELECTOR: u16 = 8;

/// The `bmRequestType` of a class request to the hub: device to host or host to device, class,
/// to the device.
const fn to_hub(direction: Direction) -> RequestType {
    RequestType::new(direction, RequestKind::Class, Recipient::Device)
}

/// The `bmRequestType` of a class request to a port: the recipient is "other", and `wIndex`
/// names the port (USB 2.0 Table 11-15).
const fn to_port(direction: Direction) -> RequestType {
    RequestType::new(direction, RequestKind::Class, Recipient::Other)
}

/// **`GetHubDescriptor`, at most `length` bytes** (USB 2.0 section 11.24.2.5): the hub class's own
/// `GET_DESCRIPTOR`, sent to the device as a class request with the hub descriptor's type in
/// `wValue`. A hub answers with fewer bytes when its descriptor is shorter, and
/// [`MAXIMUM_HUB_DESCRIPTOR_BYTES`] holds the descriptor of any hub.
///
/// # Examples
///
/// ```
/// use universal_serial_bus_host::hub::get_hub_descriptor;
///
/// assert_eq!(get_hub_descriptor(15).to_le_bytes(), [0xa0, 6, 0, 0x29, 0, 0, 15, 0]);
/// ```
#[doc(alias = "GetHubDescriptor")]
pub const fn get_hub_descriptor(length: u16) -> SetupPacket {
    SetupPacket {
        request_type: to_hub(Direction::DeviceToHost),
        request: GET_DESCRIPTOR,
        value: (HUB_DESCRIPTOR_TYPE as u16) << 8,
        index: 0,
        length,
    }
}

/// **`GetHubStatus`** (USB 2.0 section 11.24.2.6): the hub's own status and changes, four bytes
/// that [`HubStatus::parse`] reads.
///
/// # Examples
///
/// ```
/// use universal_serial_bus_host::hub::get_hub_status;
///
/// assert_eq!(get_hub_status().to_le_bytes(), [0xa0, 0, 0, 0, 0, 0, 4, 0]);
/// ```
#[doc(alias = "GetHubStatus")]
pub const fn get_hub_status() -> SetupPacket {
    SetupPacket {
        request_type: to_hub(Direction::DeviceToHost),
        request: GET_STATUS,
        value: 0,
        index: 0,
        length: STATUS_REPLY_BYTES as u16,
    }
}

/// **`ClearHubFeature` of a change bit** (USB 2.0 section 11.24.2.1): acknowledges `change`, so
/// the hub stops reporting it.
///
/// # Examples
///
/// ```
/// use universal_serial_bus_host::hub::{HubChange, clear_hub_change};
///
/// assert_eq!(clear_hub_change(HubChange::OverCurrent).to_le_bytes(), [0x20, 1, 1, 0, 0, 0, 0, 0]);
/// ```
#[doc(alias = "ClearHubFeature")]
pub const fn clear_hub_change(change: HubChange) -> SetupPacket {
    SetupPacket {
        request_type: to_hub(Direction::HostToDevice),
        request: CLEAR_FEATURE,
        value: change.selector(),
        index: 0,
        length: 0,
    }
}

/// **`SetHubDepth`** (USB 3.2 section 10.16.2.9): tells a configured USB 3 hub how many hubs are
/// between it and the root port, 0 for a hub on a root port. The hub reads its own four bits of a
/// packet's route string at that depth, so a device behind it is out of reach until the host sends
/// this. `None` for a depth past 4, since at most five hubs are between a host and a device. A USB
/// 2.0 hub does not define the request.
///
/// # Examples
///
/// ```
/// use universal_serial_bus_host::hub::set_hub_depth;
///
/// // A hub on a port of a hub on a root port.
/// let request = set_hub_depth(1).map(|request| request.to_le_bytes());
/// assert_eq!(request, Some([0x20, 12, 1, 0, 0, 0, 0, 0]));
/// assert_eq!(set_hub_depth(5), None);
/// ```
#[doc(alias = "SetHubDepth")]
pub const fn set_hub_depth(depth: u8) -> Option<SetupPacket> {
    if depth > MAXIMUM_HUB_DEPTH {
        return None;
    }
    Some(SetupPacket {
        request_type: to_hub(Direction::HostToDevice),
        request: SET_HUB_DEPTH,
        value: depth as u16,
        index: 0,
        length: 0,
    })
}

/// **Select one transaction translator per port** (USB 2.0 section 11.23.1): the `SET_INTERFACE`
/// that selects the hub interface's alternate setting with protocol
/// [`PROTOCOL_MULTIPLE_TRANSACTION_TRANSLATORS`], or `None` when the configuration offers no such
/// alternate setting. A host sends the request after `SET_CONFIGURATION`, before it drives a
/// translator; each `wIndex` of [`clear_transaction_translator_buffer`], [`reset_transaction_translator`] and [`get_transaction_translator_state`] then names
/// the downstream port whose translator carries the traffic. A hub of one translator or a
/// full-speed hub needs no request, and a port number of 1 reaches its only translator.
///
/// # Errors
///
/// [`HubError::Descriptor`] for what [`ConfigurationWalk`] refuses, and [`HubError::NoHub`] when
/// the configuration has no interface of class 9, subclass 0 at any alternate setting.
///
/// # Examples
///
/// The configuration of a real USB 2.0 hub, captured behind an xHCI controller on 2026-12-09
/// (UTC): alternate setting 0 has protocol 1 (one translator), and alternate setting 1 has
/// protocol 2 (a translator per port).
///
/// ```
/// use universal_serial_bus_host::hub::{HubError, select_multiple_transaction_translators};
///
/// # fn main() -> Result<(), HubError> {
/// let configuration = [
///     9, 2, 41, 0, 1, 1, 0, 0xe0, 0, // configuration 1, 41 bytes
///     9, 4, 0, 0, 1, 9, 0, 1, 0, // interface 0, alternate 0: one translator
///     7, 5, 0x81, 3, 1, 0, 12, // endpoint 1 IN, interrupt, 1 byte
///     9, 4, 0, 1, 1, 9, 0, 2, 0, // interface 0, alternate 1: a translator per port
///     7, 5, 0x81, 3, 1, 0, 12, // endpoint 1 IN, interrupt, 1 byte
/// ];
/// let request = select_multiple_transaction_translators(&configuration)?;
/// assert_eq!(request.map(|packet| packet.to_le_bytes()), Some([1, 11, 1, 0, 0, 0, 0, 0]));
/// # Ok(())
/// # }
/// ```
#[doc(alias = "multiple TT")]
pub fn select_multiple_transaction_translators(
    configuration: &[u8],
) -> Result<Option<SetupPacket>, HubError> {
    let walk = ConfigurationWalk::new(configuration)?;
    let mut hub_interface: Option<u8> = None;
    for descriptor in walk {
        let WalkedDescriptor::Interface(interface) = descriptor? else {
            continue;
        };
        if !is_hub_interface(&interface) {
            continue;
        }
        hub_interface = hub_interface.or(Some(interface.number()));
        if interface.alternate_setting() != 0
            && interface.protocol() == PROTOCOL_MULTIPLE_TRANSACTION_TRANSLATORS
        {
            return Ok(Some(SetupPacket::set_interface(
                interface.number(),
                interface.alternate_setting(),
            )));
        }
    }
    match hub_interface {
        Some(_) => Ok(None),
        None => Err(HubError::NoHub),
    }
}

/// **`CLEAR_TT_BUFFER` of one endpoint** (USB 2.0 section 11.24.2.3): drops what the transaction
/// translator holds for the bulk or control endpoint at `endpoint` of the device at
/// `bus_address`, so the buffer can carry traffic again.
///
/// **When to send it:** after a bulk or control split transaction fails in a way that may leave
/// the translator's buffer in its busy state, before the host retries the endpoint, and as part of
/// clearing the endpoint's halt for a full-speed or low-speed endpoint behind a translator (USB
/// 2.0 section 11.17.5). A control endpoint uses both directions, and the request names one, so
/// the host sends it once with `endpoint` `0x00` and once with `0x80` (Linux's
/// `hub_clear_tt_buffer` does). A request for a buffer the translator does not hold is not an
/// error; the hub does nothing. `endpoint` is `bEndpointAddress`'s form: the endpoint number in
/// bits 3:0 and `IN` in bit 7, so `0x82` is endpoint 2 `IN`. `bus_address` is the address the
/// device had when the transaction failed, 0 through 127. `translator_port` is 1 for a hub of one
/// translator.
///
/// The fields go where Table 11-18 puts them. This builder answers `None` for an address above 127,
/// a reserved bit 6:4 in `endpoint`, a bulk request for endpoint 0 (which is always the control
/// pipe), and an isochronous or interrupt endpoint, for which the request is undefined.
///
/// Linux's `hub_clear_tt_buffer` shifts the type by 11 as the table does; FreeBSD's
/// `usbd_req_clear_tt_buffer` shifts it by 12, which lands in bits 13:12.
///
/// # Examples
///
/// A bulk endpoint 2 `IN` of the device at address 5, behind the translator of port 3:
///
/// ```
/// use core::num::NonZeroU8;
/// use universal_serial_bus_host::descriptor::TransferType;
/// use universal_serial_bus_host::hub::clear_transaction_translator_buffer;
///
/// let port = NonZeroU8::new(3).unwrap();
/// let request = clear_transaction_translator_buffer(5, 0x82, TransferType::Bulk, port);
/// assert_eq!(request.map(|packet| packet.to_le_bytes()), Some([0x23, 8, 0x52, 0x90, 3, 0, 0, 0]));
/// ```
#[doc(alias = "CLEAR_TT_BUFFER")]
pub const fn clear_transaction_translator_buffer(
    bus_address: u8,
    endpoint: u8,
    transfer_type: TransferType,
    translator_port: NonZeroU8,
) -> Option<SetupPacket> {
    if bus_address > MAXIMUM_BUS_ADDRESS || endpoint & 0x70 != 0 {
        return None;
    }
    if matches!(transfer_type, TransferType::Bulk) && endpoint & 0x0f == 0 {
        return None;
    }
    let Some(endpoint_type) = translator_endpoint_type(transfer_type) else {
        return None;
    };
    let direction = if endpoint & 0x80 != 0 { 1 << 15 } else { 0 };
    Some(SetupPacket {
        request_type: to_port(Direction::HostToDevice),
        request: CLEAR_TRANSACTION_TRANSLATOR_BUFFER,
        value: (endpoint & 0x0f) as u16
            | ((bus_address as u16) << 4)
            | (endpoint_type << 11)
            | direction,
        index: translator_port.get() as u16,
        length: 0,
    })
}

/// `CLEAR_TT_BUFFER`'s endpoint type bits (USB 2.0 Table 11-18): 0 for a control endpoint and 2
/// for a bulk endpoint. The request is defined for no other type, so the other two answer `None`.
const fn translator_endpoint_type(transfer_type: TransferType) -> Option<u16> {
    match transfer_type {
        TransferType::Control => Some(0),
        TransferType::Bulk => Some(2),
        TransferType::Isochronous | TransferType::Interrupt => None,
    }
}

/// **`RESET_TT` of a translator** (USB 2.0 section 11.24.2.9): returns the translator of
/// `translator_port` to the state it had just after the hub was configured, clearing its buffers,
/// pipeline and state machines.
///
/// **When to send it:** when the translator no longer functions correctly, or when
/// [`clear_transaction_translator_buffer`] did not free the buffer the host needs, so the endpoint behind it cannot
/// carry traffic. A host may also reset the translator of a device it is resetting when that
/// device shares the translator with no other full-speed or low-speed device (FreeBSD's
/// `usbd_req_reset_tt` does). The reset covers the translator alone: the hub's ports and the
/// devices on them keep working, so no new enumeration follows. It is the only standardized way
/// to restart a translator after `STOP_TT` (section 11.24.2.11).
///
/// `translator_port` is 1 for a hub of one translator.
///
/// # Examples
///
/// ```
/// use core::num::NonZeroU8;
/// use universal_serial_bus_host::hub::reset_transaction_translator;
///
/// let port = NonZeroU8::new(3).unwrap();
/// assert_eq!(reset_transaction_translator(port).to_le_bytes(), [0x23, 9, 0, 0, 3, 0, 0, 0]);
/// ```
#[doc(alias = "RESET_TT")]
pub const fn reset_transaction_translator(translator_port: NonZeroU8) -> SetupPacket {
    SetupPacket {
        request_type: to_port(Direction::HostToDevice),
        request: RESET_TRANSACTION_TRANSLATOR,
        value: 0,
        index: translator_port.get() as u16,
        length: 0,
    }
}

/// **`GET_TT_STATE` of a translator** (USB 2.0 section 11.24.2.8): asks for the translator's
/// internal state, at most `length` bytes. The reply's first four bytes are `TT_Return_Flags`, of
/// which bits 15:0 are reserved and zero and bits 31:16 are vendor specific; the rest is
/// vendor specific.
///
/// **When to send it:** for debugging, and only after `STOP_TT` (section 11.24.2.11) has stopped
/// the translator, since a translator processes this request only then. This module builds no
/// `STOP_TT`. A host recovers a translator with [`clear_transaction_translator_buffer`] or [`reset_transaction_translator`], not with this
/// request.
///
/// `wValue` carries `TT_Flags`: bits 7:0 are reserved and zero, and bits 15:8 are vendor specific,
/// which this builder sends as zero. `translator_port` is 1 for a hub of one translator.
///
/// # Examples
///
/// ```
/// use core::num::NonZeroU8;
/// use universal_serial_bus_host::hub::get_transaction_translator_state;
///
/// let port = NonZeroU8::new(3).unwrap();
/// assert_eq!(get_transaction_translator_state(port, 4).to_le_bytes(), [0xa3, 0x0a, 0, 0, 3, 0, 4, 0]);
/// ```
#[doc(alias = "GET_TT_STATE")]
pub const fn get_transaction_translator_state(
    translator_port: NonZeroU8,
    length_bytes: u16,
) -> SetupPacket {
    SetupPacket {
        request_type: to_port(Direction::DeviceToHost),
        request: GET_TRANSACTION_TRANSLATOR_STATE,
        value: 0,
        index: translator_port.get() as u16,
        length: length_bytes,
    }
}

/// **`GetPortStatus` of `port`** (USB 2.0 section 11.24.2.7): the port's status and changes, four
/// bytes that [`PortStatus::parse`] reads.
///
/// # Examples
///
/// ```
/// use core::num::NonZeroU8;
/// use universal_serial_bus_host::hub::get_port_status;
///
/// let port = NonZeroU8::new(3).unwrap();
/// assert_eq!(get_port_status(port).to_le_bytes(), [0xa3, 0, 0, 0, 3, 0, 4, 0]);
/// ```
#[doc(alias = "GetPortStatus")]
pub const fn get_port_status(port: NonZeroU8) -> SetupPacket {
    SetupPacket {
        request_type: to_port(Direction::DeviceToHost),
        request: GET_STATUS,
        value: 0,
        index: port.get() as u16,
        length: STATUS_REPLY_BYTES as u16,
    }
}

/// `SetPortFeature` of `selector` on `port`. Private, so that each defined pair of request and
/// feature has its own function and no other pair can be built.
const fn set_port_feature(port: NonZeroU8, selector: u16) -> SetupPacket {
    SetupPacket {
        request_type: to_port(Direction::HostToDevice),
        request: SET_FEATURE,
        value: selector,
        index: port.get() as u16,
        length: 0,
    }
}

/// `ClearPortFeature` of `selector` on `port`, private as [`set_port_feature`] is.
const fn clear_port_feature(port: NonZeroU8, selector: u16) -> SetupPacket {
    SetupPacket {
        request_type: to_port(Direction::HostToDevice),
        request: CLEAR_FEATURE,
        value: selector,
        index: port.get() as u16,
        length: 0,
    }
}

/// **`SetPortFeature(PORT_POWER)` on `port`** (USB 2.0 section 11.24.2.13): powers the port.
/// [`power_on_all_ports`] builds it for every port of a hub.
///
/// # Examples
///
/// ```
/// use core::num::NonZeroU8;
/// use universal_serial_bus_host::hub::set_port_power;
///
/// let port = NonZeroU8::new(2).unwrap();
/// assert_eq!(set_port_power(port).to_le_bytes(), [0x23, 3, 8, 0, 2, 0, 0, 0]);
/// ```
#[doc(alias = "SetPortFeature")]
#[doc(alias = "PORT_POWER")]
pub const fn set_port_power(port: NonZeroU8) -> SetupPacket {
    set_port_feature(port, PORT_POWER_SELECTOR)
}

/// **`ClearPortFeature(PORT_POWER)` on `port`** (USB 2.0 section 11.24.2.2): turns the port's
/// power off.
///
/// # Examples
///
/// ```
/// use core::num::NonZeroU8;
/// use universal_serial_bus_host::hub::clear_port_power;
///
/// let port = NonZeroU8::new(2).unwrap();
/// assert_eq!(clear_port_power(port).to_le_bytes(), [0x23, 1, 8, 0, 2, 0, 0, 0]);
/// ```
#[doc(alias = "ClearPortFeature")]
#[doc(alias = "PORT_POWER")]
pub const fn clear_port_power(port: NonZeroU8) -> SetupPacket {
    clear_port_feature(port, PORT_POWER_SELECTOR)
}

/// **`SetPortFeature(PORT_RESET)` on `port`** (USB 2.0 section 11.24.2.13): starts a reset of
/// the device on the port. The hub ends the reset itself, enables the port and reports
/// [`PortChange::Reset`]; no request clears `PORT_RESET`.
///
/// # Examples
///
/// ```
/// use core::num::NonZeroU8;
/// use universal_serial_bus_host::hub::set_port_reset;
///
/// let port = NonZeroU8::new(2).unwrap();
/// assert_eq!(set_port_reset(port).to_le_bytes(), [0x23, 3, 4, 0, 2, 0, 0, 0]);
/// ```
#[doc(alias = "SetPortFeature")]
#[doc(alias = "PORT_RESET")]
pub const fn set_port_reset(port: NonZeroU8) -> SetupPacket {
    set_port_feature(port, PORT_RESET_SELECTOR)
}

/// **`ClearPortFeature(PORT_ENABLE)` on `port`** (USB 2.0 section 11.24.2.2): disables the
/// port, so no traffic passes through it. No request enables a port again but a reset
/// ([`set_port_reset`]).
///
/// # Examples
///
/// ```
/// use core::num::NonZeroU8;
/// use universal_serial_bus_host::hub::clear_port_enable;
///
/// let port = NonZeroU8::new(2).unwrap();
/// assert_eq!(clear_port_enable(port).to_le_bytes(), [0x23, 1, 1, 0, 2, 0, 0, 0]);
/// ```
#[doc(alias = "ClearPortFeature")]
#[doc(alias = "PORT_ENABLE")]
pub const fn clear_port_enable(port: NonZeroU8) -> SetupPacket {
    clear_port_feature(port, PORT_ENABLE_SELECTOR)
}

/// **`SetPortFeature(PORT_SUSPEND)` on `port`** (USB 2.0 section 11.24.2.13): suspends the
/// port.
///
/// # Examples
///
/// ```
/// use core::num::NonZeroU8;
/// use universal_serial_bus_host::hub::set_port_suspend;
///
/// let port = NonZeroU8::new(2).unwrap();
/// assert_eq!(set_port_suspend(port).to_le_bytes(), [0x23, 3, 2, 0, 2, 0, 0, 0]);
/// ```
#[doc(alias = "SetPortFeature")]
#[doc(alias = "PORT_SUSPEND")]
pub const fn set_port_suspend(port: NonZeroU8) -> SetupPacket {
    set_port_feature(port, PORT_SUSPEND_SELECTOR)
}

/// **`ClearPortFeature(PORT_SUSPEND)` on `port`** (USB 2.0 section 11.24.2.2): starts to
/// resume the suspended device on the port. The hub reports [`PortChange::Suspend`] when the
/// resume ends.
///
/// # Examples
///
/// ```
/// use core::num::NonZeroU8;
/// use universal_serial_bus_host::hub::clear_port_suspend;
///
/// let port = NonZeroU8::new(2).unwrap();
/// assert_eq!(clear_port_suspend(port).to_le_bytes(), [0x23, 1, 2, 0, 2, 0, 0, 0]);
/// ```
#[doc(alias = "ClearPortFeature")]
#[doc(alias = "PORT_SUSPEND")]
pub const fn clear_port_suspend(port: NonZeroU8) -> SetupPacket {
    clear_port_feature(port, PORT_SUSPEND_SELECTOR)
}

/// **`ClearPortFeature` of a change bit on `port`** (USB 2.0 section 11.24.2.2): acknowledges
/// `change`, so the hub stops reporting it.
///
/// # Examples
///
/// Acknowledge port 3's connection change:
///
/// ```
/// use core::num::NonZeroU8;
/// use universal_serial_bus_host::hub::{PortChange, clear_port_change};
///
/// let port = NonZeroU8::new(3).unwrap();
/// assert_eq!(clear_port_change(port, PortChange::Connection).to_le_bytes(), [0x23, 1, 16, 0, 3, 0, 0, 0]);
/// ```
#[doc(alias = "ClearPortFeature")]
pub const fn clear_port_change(port: NonZeroU8, change: PortChange) -> SetupPacket {
    clear_port_feature(port, change.selector())
}

/// **How long a connection must hold still before the host resets the port**: 100 milliseconds,
/// the attach debounce interval `TATTDB` (USB 2.0 section 7.1.7.3). The interval starts when the
/// host learns of the connection and starts again after a disconnect.
///
/// [`PortConnection`] reads the port's status once at each end of the interval. Nothing between
/// is missed: the hub sets `C_PORT_CONNECTION` on any change of the connection (USB 2.0 section
/// 11.24.2.7.2.1) and keeps it set until the host clears it, so one read at the end shows any
/// disconnect within the interval.
pub const CONNECTION_DEBOUNCE_MILLISECONDS: u16 = 100;
/// **How long [`PortConnection`] waits for a connection to hold still** before it gives up: one
/// second, ten debounce intervals. The specification sets no limit, and neither OpenBSD nor
/// FreeBSD bounds a debounce, since each waits once and then resets. Ten tries is the bound
/// OpenBSD's `usbd_reset_port` (`sys/dev/usb/usb_subr.c`) gives a reset.
pub const CONNECTION_DEBOUNCE_TIMEOUT_MILLISECONDS: u16 = 1000;
/// **How often [`PortConnection`] reads a port's status while the hub resets it**: every 10
/// milliseconds, the shortest reset a hub drives, which USB 2.0 section 7.1.7.5 names `TDRST`, so
/// the first read comes no earlier than a reset can end.
pub const RESET_POLL_MILLISECONDS: u16 = 10;
/// **How long [`PortConnection`] waits for a hub to end a port's reset** before it gives up: 500
/// milliseconds, the ten reads of OpenBSD's `usbd_reset_port` (`sys/dev/usb/usb_subr.c`), each
/// `USB_PORT_RESET_DELAY` of 50 milliseconds (`sys/dev/usb/usb.h`) after the last; NetBSD's is the
/// same. A hub drives the reset for 10 to 20 milliseconds, the `TDRST` of USB 2.0 section 11.5.1.5
/// and Table 7-13, so this leaves room for a slow hub and a slow host.
pub const RESET_TIMEOUT_MILLISECONDS: u16 = 500;
/// **How long [`PortConnection`] waits for a hub to end a USB 3 port's warm reset** before it
/// gives up: 1000 milliseconds, the bound FreeBSD's `usbd_req_warm_reset_port`
/// (`sys/dev/usb/usb_request.c`) gives its polls. The plan polls every
/// [`RESET_POLL_MILLISECONDS`]; FreeBSD polls every `usb_port_reset_delay`, 50 milliseconds by
/// default (`USB_PORT_RESET_DELAY`, `sys/dev/usb/usb.h`).
pub const WARM_RESET_TIMEOUT_MILLISECONDS: u16 = 1000;
/// **How long a device may take to recover from a reset** before the host sends it a request:
/// 250 milliseconds, OpenBSD's `USB_PORT_RESET_RECOVERY` (`sys/dev/usb/usb.h`).
///
/// The specification asks for at least 10 milliseconds (`TRSTRCY`, USB 2.0 sections 7.1.7.5 and
/// 9.2.6.2). OpenBSD keeps that value under `#if 0` and uses 250 to allow for devices that do not
/// conform. That is the same branch of the header [`RESET_TIMEOUT_MILLISECONDS`] comes from.
/// NetBSD and FreeBSD wait 20 milliseconds.
pub const RESET_RECOVERY_MILLISECONDS: u16 = 250;

/// **Power on every port of a hub**: `SetPortFeature(PORT_POWER)` for ports 1 to
/// [`HubDescriptor::ports`], in order (USB 2.0 section 11.11). After the last, the host waits
/// [`HubDescriptor::power_on_to_power_good_milliseconds`] before it reads a port's status. A hub
/// that switches no power, or switches all its ports together, accepts the request on each port
/// all the same (USB 2.0 section 11.24.2.13), so the host sends it to every hub.
///
/// # Examples
///
/// QEMU's `usb-hub`, with eight ports:
///
/// ```
/// use universal_serial_bus_host::hub::{HubDescriptor, power_on_all_ports};
///
/// let hub = HubDescriptor::parse(&[10, 0x29, 8, 0x0a, 0, 1, 0, 0, 0, 0xff]).unwrap();
/// let requests: Vec<_> = power_on_all_ports(&hub).map(|p| p.to_le_bytes()).collect();
/// assert_eq!(requests.len(), 8);
/// assert_eq!(requests[7], [0x23, 3, 8, 0, 8, 0, 0, 0]);
/// ```
#[doc(alias = "PORT_POWER")]
pub fn power_on_all_ports(descriptor: &HubDescriptor) -> impl Iterator<Item = SetupPacket> + use<> {
    (1..=descriptor.ports())
        .filter_map(NonZeroU8::new)
        .map(set_port_power)
}

/// **What [`PortConnection::action`] asks the host to do.**
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortAction {
    /// Send this request to the hub's control endpoint, then hand the data stage's bytes to
    /// [`PortConnection::advance`]: the four bytes of a [`get_port_status`], or none for the
    /// requests that carry no data stage.
    Request(SetupPacket),
    /// Wait this many milliseconds, then call [`PortConnection::advance`] with no bytes.
    Wait {
        /// How long to wait.
        milliseconds: u16,
    },
}

/// **What [`PortConnection::advance`] answers**: the plan with its next action, or how the port
/// ended.
///
/// A later release may report how a port ended in a new way, such as a change read during a
/// debounce or a reset, so a `match` on it ends in a wildcard arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[must_use = "the plan continues only through the value `Continue` carries"]
#[non_exhaustive]
pub enum PortProgress {
    /// Carry out the returned plan's [`PortConnection::action`].
    Continue(PortConnection),
    /// The port is reset and enabled and the reset recovery time has passed: a device at `speed`
    /// answers at address 0, and the host enumerates it. A plan started with
    /// [`PortConnection::after_status_change`] ends here only after a connection change, so a device the host
    /// had on this port is gone and the host tears it down first.
    Enabled {
        /// The device's speed, as the port's status reports it.
        speed: Speed,
    },
    /// Nothing is plugged into the port, or the device was unplugged before its port was enabled.
    /// Every change bit the port reported is cleared. A device the host had on this port is gone.
    Empty,
    /// A status change that was not a connection change, such as the end of a suspend, an
    /// over-current or the hub disabling the port: the change bits are cleared, and the status is
    /// as the hub reported it before they were. The plan does not say whether the device is still
    /// usable, so the host reads the status. A port the hub disabled (`C_PORT_ENABLE` with the
    /// port no longer enabled, USB 2.0 section 11.24.2.7.2.2) has lost its device: the host tears
    /// it down, and may start a new plan with [`PortConnection::new`]. A port the hub no longer
    /// powers, as after an over-current, has lost its device too, and the host powers it again
    /// before it starts a new plan.
    OtherChange(PortStatus),
    /// The same for a USB 3 port: a link-state change, such as U3, resume or the inactive state, an
    /// over-current or a configuration error. A USB 3 hub has no enable change, so a port it
    /// disabled shows as a link-state change to [`LinkState::Disabled`] or
    /// [`LinkState::Inactive`]. A link-state change clears the same way, and the host reads the
    /// link state in the returned status.
    SuperSpeedOtherChange(SuperSpeedPortStatus),
}

/// How the plan reads a port's status and acknowledges its changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PortKind {
    /// A USB 2.0 port, whose status is [`PortStatus`].
    Usb2,
    /// A USB 3 port, whose status is [`SuperSpeedPortStatus`].
    SuperSpeed,
}

impl PortKind {
    /// Parse a `GET_STATUS` reply as this kind of port reads it.
    fn parse(self, reply: &[u8]) -> Result<ObservedStatus, StatusReplyError> {
        Ok(match self {
            PortKind::Usb2 => ObservedStatus::Usb2(PortStatus::parse(reply)?),
            PortKind::SuperSpeed => ObservedStatus::SuperSpeed(SuperSpeedPortStatus::parse(reply)?),
        })
    }
}

/// A port's status as either kind of port reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ObservedStatus {
    /// A USB 2.0 port's status.
    Usb2(PortStatus),
    /// A USB 3 port's status.
    SuperSpeed(SuperSpeedPortStatus),
}

impl ObservedStatus {
    /// Whether a device is plugged into the port.
    pub(crate) const fn is_connected(self) -> bool {
        match self {
            ObservedStatus::Usb2(status) => status.is_connected(),
            ObservedStatus::SuperSpeed(status) => status.is_connected(),
        }
    }

    /// Whether the port is powered.
    pub(crate) const fn is_powered(self) -> bool {
        match self {
            ObservedStatus::Usb2(status) => status.is_powered(),
            ObservedStatus::SuperSpeed(status) => status.is_powered(),
        }
    }

    /// Whether the port is enabled and carries traffic.
    pub(crate) const fn is_enabled(self) -> bool {
        match self {
            ObservedStatus::Usb2(status) => status.is_enabled(),
            ObservedStatus::SuperSpeed(status) => status.is_enabled(),
        }
    }

    /// The device's speed when the port reports one.
    pub(crate) const fn speed(self) -> Option<Speed> {
        match self {
            ObservedStatus::Usb2(status) => status.speed(),
            ObservedStatus::SuperSpeed(status) => status.speed(),
        }
    }

    /// Whether the connection changed.
    pub(crate) const fn has_connection_change(self) -> bool {
        match self {
            ObservedStatus::Usb2(status) => status.has_changed(PortChange::Connection),
            ObservedStatus::SuperSpeed(status) => {
                status.has_changed(SuperSpeedPortChange::Connection)
            }
        }
    }

    /// Whether the port finished a reset.
    pub(crate) const fn has_reset_change(self) -> bool {
        match self {
            ObservedStatus::Usb2(status) => status.has_changed(PortChange::Reset),
            ObservedStatus::SuperSpeed(status) => status.has_changed(SuperSpeedPortChange::Reset),
        }
    }

    /// Whether the port finished a warm reset. Only a USB 3 port has one.
    pub(crate) const fn has_warm_reset_change(self) -> bool {
        match self {
            ObservedStatus::Usb2(_) => false,
            ObservedStatus::SuperSpeed(status) => {
                status.has_changed(SuperSpeedPortChange::WarmReset)
            }
        }
    }

    /// Whether the port's link state needs a warm reset before a hot reset.
    pub(crate) const fn requires_warm_reset(self) -> bool {
        match self {
            ObservedStatus::Usb2(_) => false,
            ObservedStatus::SuperSpeed(status) => status.link_state().requires_warm_reset(),
        }
    }

    /// The change bits the hub set.
    pub(crate) const fn change_bits(self) -> u16 {
        match self {
            ObservedStatus::Usb2(status) => status.change_word(),
            ObservedStatus::SuperSpeed(status) => status.change_word(),
        }
    }

    /// The change as the host reports it.
    pub(crate) fn other_change(self) -> PortProgress {
        match self {
            ObservedStatus::Usb2(status) => PortProgress::OtherChange(status),
            ObservedStatus::SuperSpeed(status) => PortProgress::SuperSpeedOtherChange(status),
        }
    }
}

/// **Why a port could not be brought up.** A later release may add a refusal, so a `match` on
/// it ends in a wildcard arm.
///
/// The plan clears each change bit it reads before it decides. So after any refusal but a refused
/// status reply, the hub does not name the port again for the changes it reported.
///
/// After [`PortConnectionError::ResetTimedOut`] the port may be enabled, with a device answering
/// at address 0, or the hub may still be resetting it. After
/// [`PortConnectionError::ConnectionUnstable`] the port may be enabled too, when the connection
/// changed as a reset ended and the debounce that followed never held still. After
/// [`PortConnectionError::NotEnabled`] read while `PORT_RESET` still showed the port resetting,
/// the hub may yet enable it. After any of the four, before the host resets another port, it
/// disables this one: a USB 2.0 port with [`clear_port_enable`], and a USB 3 port, which has no
/// `PORT_ENABLE` the host may clear, with [`set_port_link_state`] to [`LinkState::Disabled`] (USB
/// 3.2 section 10.16.2.10). To try the port again, the host starts a new plan: for a USB 2.0 port
/// with [`PortConnection::new`], and for a USB 3 port with [`PortConnection::new_super_speed`],
/// after it moves a port it disabled back to [`LinkState::ReceiveDetect`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum PortConnectionError {
    /// A `GET_STATUS` reply was refused.
    StatusReply(StatusReplyError),
    /// The port has no power. Power it with [`power_on_all_ports`] first.
    NotPowered,
    /// The connection did not hold still for [`CONNECTION_DEBOUNCE_MILLISECONDS`] within
    /// [`CONNECTION_DEBOUNCE_TIMEOUT_MILLISECONDS`].
    ConnectionUnstable,
    /// The hub did not report the end of the reset (`C_PORT_RESET`) within
    /// [`RESET_TIMEOUT_MILLISECONDS`]. It may still be resetting the port, or it may have enabled
    /// the port without setting the bit.
    ResetTimedOut,
    /// The hub did not report the end of a USB 3 port's warm reset (`C_BH_PORT_RESET`) within
    /// [`WARM_RESET_TIMEOUT_MILLISECONDS`]. It may still be warming the port, or it may have
    /// retrained the link without setting the bit.
    WarmResetTimedOut,
    /// The hub ended the reset without enabling the port, which it does when the device does not
    /// answer the reset as a device of any speed should.
    NotEnabled,
}

impl From<StatusReplyError> for PortConnectionError {
    /// The refused status reply, as [`PortConnectionError::StatusReply`].
    fn from(refusal: StatusReplyError) -> PortConnectionError {
        PortConnectionError::StatusReply(refusal)
    }
}

/// One line in lower case with no closing period. A refused reply prints as its
/// [`StatusReplyError`] does.
impl core::fmt::Display for PortConnectionError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::StatusReply(refusal) => refusal.fmt(f),
            Self::NotPowered => f.write_str("the port has no power"),
            Self::ConnectionUnstable => write!(
                f,
                "the connection did not hold still for {CONNECTION_DEBOUNCE_MILLISECONDS} \
                 milliseconds in {CONNECTION_DEBOUNCE_TIMEOUT_MILLISECONDS} milliseconds"
            ),
            Self::ResetTimedOut => f.write_str("the hub did not end the port's reset in time"),
            Self::WarmResetTimedOut => {
                f.write_str("the hub did not end the port's warm reset in time")
            }
            Self::NotEnabled => f.write_str("the reset ended with the port disabled"),
        }
    }
}

/// A refused reply prints as its own refusal, so `source` is `None` and the message is not
/// printed twice.
impl core::error::Error for PortConnectionError {}

/// What the plan is doing between status reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Phase {
    /// The first read after a status change bit: a connection change starts a debounce; any
    /// other change is cleared and reported.
    Changed,
    /// Waiting for the connection to hold still for one debounce interval. `connected` is the
    /// state the read at the start of the interval showed, `None` before the first read.
    Debounce {
        elapsed: u16,
        connected: Option<bool>,
    },
    /// The hub is resetting the port.
    Resetting { elapsed: u16 },
    /// The hub is warming a USB 3 port's link.
    Warming { elapsed: u16 },
}

/// Where the plan is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stage {
    /// Read the port's status, then go on in `phase`.
    ReadStatus(Phase),
    /// Clear the lowest change bit in `pending`, then the rest, then decide on `status` in
    /// `phase`.
    Clear {
        pending: u16,
        status: ObservedStatus,
        phase: Phase,
    },
    /// Wait `milliseconds`, then read the status again in `phase`.
    Wait { milliseconds: u16, phase: Phase },
    /// Ask the hub to warm-reset a USB 3 port.
    WarmReset,
    /// Ask the hub to reset the port.
    Reset,
    /// Wait the reset recovery time, then report the port enabled at `speed`.
    Recover { speed: Speed },
}

/// **One port of a hub, from a connection to a device the host can enumerate** (USB 2.0 sections
/// 7.1.7.3, 7.1.7.5 and 11.24.2). The plan reads the port's status and clears every change bit it
/// reports. It waits for the connection to hold still for [`CONNECTION_DEBOUNCE_MILLISECONDS`],
/// resets the port and waits for the hub to end the reset. Then it checks that the port is
/// enabled and waits the reset recovery time. It ends in [`PortProgress::Enabled`] with the
/// device's speed, and the host then enumerates the device at address 0 at that speed, routed to
/// this port.
///
/// It is pure computation: it builds each request and reads each reply, and the host carries the
/// requests and keeps the time. [`PortConnection::advance`] takes the plan by value, so a plan
/// that has ended cannot be driven further. Every request it builds goes to its own port.
///
/// Start one with [`PortConnection::new`] for each USB 2.0 port after the hub is powered on, and
/// with [`PortConnection::after_status_change`] for each one the status change endpoint names
/// ([`HubDescriptor::status_changes`]). A USB 3 hub starts a plan with
/// [`PortConnection::new_super_speed`] or [`PortConnection::after_status_change_super_speed`]; its
/// plan warms a link that needs it before the hot reset. Only one device may answer at address 0
/// at a time, so a host brings up one port and enumerates its device to the end of `SET_ADDRESS`
/// before it resets the next. [`PortConnection::action`] shows the host's loop.
///
/// The plan sets no limit on how many times it resets a port. A connection change read during a
/// reset starts the debounce again, so a hub that reports a new connection during every reset
/// keeps the plan running; each debounce and each reset is bounded, and the host may give up on
/// its own clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PortConnection {
    pub(crate) port: NonZeroU8,
    pub(crate) kind: PortKind,
    pub(crate) stage: Stage,
}

impl PortConnection {
    /// The plan for `port` of a USB 2.0 hub just powered on: debounce whatever the port shows,
    /// then reset it if a device holds still on it.
    pub const fn new(port: NonZeroU8) -> PortConnection {
        PortConnection {
            port,
            kind: PortKind::Usb2,
            stage: Stage::ReadStatus(Phase::Debounce {
                elapsed: 0,
                connected: None,
            }),
        }
    }

    /// The plan for `port` of a USB 3 hub just powered on: debounce whatever the port shows,
    /// warm-reset a link state that needs one, then hot-reset it if a device holds still on it.
    pub const fn new_super_speed(port: NonZeroU8) -> PortConnection {
        PortConnection {
            port,
            kind: PortKind::SuperSpeed,
            stage: Stage::ReadStatus(Phase::Debounce {
                elapsed: 0,
                connected: None,
            }),
        }
    }

    /// The plan for a USB 2.0 `port` after the status change endpoint named it: read and clear
    /// its changes, then bring it up if the connection changed, or report
    /// [`PortProgress::OtherChange`] if not.
    pub const fn after_status_change(port: NonZeroU8) -> PortConnection {
        PortConnection {
            port,
            kind: PortKind::Usb2,
            stage: Stage::ReadStatus(Phase::Changed),
        }
    }

    /// The plan for a USB 3 `port` after the status change endpoint named it: read and clear its
    /// changes, then bring it up if the connection changed, or report
    /// [`PortProgress::SuperSpeedOtherChange`] if not.
    pub const fn after_status_change_super_speed(port: NonZeroU8) -> PortConnection {
        PortConnection {
            port,
            kind: PortKind::SuperSpeed,
            stage: Stage::ReadStatus(Phase::Changed),
        }
    }

    /// The port this plan drives.
    pub const fn port(&self) -> NonZeroU8 {
        self.port
    }

    /// Whether this plan reads a USB 3 port's status and changes.
    pub const fn is_super_speed(&self) -> bool {
        matches!(self.kind, PortKind::SuperSpeed)
    }

    /// **What the host does next.**
    ///
    /// # Examples
    ///
    /// The host's loop, with the hub played by a stand-in that answers as QEMU's `usb-hub` does with
    /// a full-speed keyboard on port 1:
    ///
    /// ```
    /// use core::num::NonZeroU8;
    /// use universal_serial_bus_host::descriptor::Speed;
    /// use universal_serial_bus_host::hub::{
    ///     PortAction, PortConnection, PortConnectionError, PortProgress,
    /// };
    ///
    /// # fn main() -> Result<(), PortConnectionError> {
    /// let mut status = [0x01, 0x01, 0x01, 0x00]; // connected and powered, connection changed
    /// let mut port = PortConnection::new(NonZeroU8::new(1).unwrap());
    /// let speed = loop {
    ///     let reply: &[u8] = match port.action() {
    ///         PortAction::Request(packet) => match (packet.request, packet.value) {
    ///             (0, _) => &status,                    // GET_STATUS
    ///             (1, 16) => { status[2] &= !1; &[] }   // clear C_PORT_CONNECTION
    ///             (3, 4) => { status = [0x03, 0x01, 0x10, 0x00]; &[] } // reset: enabled, C_PORT_RESET
    ///             (1, 20) => { status[2] &= !0x10; &[] } // clear C_PORT_RESET
    ///             _ => &[],
    ///         },
    ///         PortAction::Wait { milliseconds: _ } => &[], // the host sleeps here
    ///     };
    ///     match port.advance(reply)? {
    ///         PortProgress::Continue(next) => port = next,
    ///         PortProgress::Enabled { speed } => break speed,
    ///         other => panic!("{other:?}"),
    ///     }
    /// };
    /// assert_eq!(speed, Speed::Full);
    /// # Ok(())
    /// # }
    /// ```
    pub const fn action(&self) -> PortAction {
        match self.stage {
            Stage::ReadStatus(_) => PortAction::Request(get_port_status(self.port)),
            Stage::Clear { pending, .. } => PortAction::Request(match self.kind {
                PortKind::Usb2 => clear_port_change(self.port, lowest_change(pending)),
                PortKind::SuperSpeed => {
                    clear_super_speed_port_change(self.port, lowest_super_speed_change(pending))
                }
            }),
            Stage::Wait { milliseconds, .. } => PortAction::Wait { milliseconds },
            Stage::WarmReset => PortAction::Request(set_port_warm_reset(self.port)),
            Stage::Reset => PortAction::Request(set_port_reset(self.port)),
            Stage::Recover { .. } => PortAction::Wait {
                milliseconds: RESET_RECOVERY_MILLISECONDS,
            },
        }
    }

    /// **Take the reply to [`PortConnection::action`]**: the bytes of a `GET_STATUS` reply,
    /// or none after a request with no data stage or a wait.
    ///
    /// # Errors
    ///
    /// [`PortConnectionError::StatusReply`] when a status reply is refused. The other variants mean
    /// the port cannot be brought up: no power, a connection that does not hold still, a reset
    /// that does not end, or one that ends with the port disabled. [`PortConnectionError`] says
    /// what state each leaves the port in.
    pub fn advance(self, reply: &[u8]) -> Result<PortProgress, PortConnectionError> {
        let (port, kind) = (self.port, self.kind);
        let next = |stage| Ok(PortProgress::Continue(PortConnection { port, kind, stage }));
        match self.stage {
            Stage::ReadStatus(phase) => {
                let status = kind.parse(reply)?;
                let pending = status.change_bits();
                if pending != 0 {
                    next(Stage::Clear {
                        pending,
                        status,
                        phase,
                    })
                } else {
                    decide(port, kind, status, phase)
                }
            }
            Stage::Clear {
                pending,
                status,
                phase,
            } => {
                let pending = pending & (pending - 1);
                if pending != 0 {
                    next(Stage::Clear {
                        pending,
                        status,
                        phase,
                    })
                } else {
                    decide(port, kind, status, phase)
                }
            }
            Stage::Wait { phase, .. } => next(Stage::ReadStatus(phase)),
            Stage::WarmReset => next(Stage::Wait {
                milliseconds: RESET_POLL_MILLISECONDS,
                phase: Phase::Warming {
                    elapsed: RESET_POLL_MILLISECONDS,
                },
            }),
            Stage::Reset => next(Stage::Wait {
                milliseconds: RESET_POLL_MILLISECONDS,
                phase: Phase::Resetting {
                    elapsed: RESET_POLL_MILLISECONDS,
                },
            }),
            Stage::Recover { speed } => Ok(PortProgress::Enabled { speed }),
        }
    }
}

/// The lowest change bit set in `pending`, which is a nonzero `wPortChange` with only the defined
/// bits 0 to 4 set.
const fn lowest_change(pending: u16) -> PortChange {
    match pending.trailing_zeros() {
        0 => PortChange::Connection,
        1 => PortChange::Enable,
        2 => PortChange::Suspend,
        3 => PortChange::OverCurrent,
        _ => PortChange::Reset,
    }
}

/// The lowest change bit set in `pending`, which is a nonzero `wPortChange` with only the defined
/// bits 0, 3, 4, 5, 6 and 7 set.
const fn lowest_super_speed_change(pending: u16) -> SuperSpeedPortChange {
    match pending.trailing_zeros() {
        0 => SuperSpeedPortChange::Connection,
        3 => SuperSpeedPortChange::OverCurrent,
        4 => SuperSpeedPortChange::Reset,
        5 => SuperSpeedPortChange::WarmReset,
        6 => SuperSpeedPortChange::LinkState,
        _ => SuperSpeedPortChange::ConfigurationError,
    }
}

/// What a status read means in `phase`, once its change bits are cleared.
fn decide(
    port: NonZeroU8,
    kind: PortKind,
    status: ObservedStatus,
    phase: Phase,
) -> Result<PortProgress, PortConnectionError> {
    let next = |stage| Ok(PortProgress::Continue(PortConnection { port, kind, stage }));
    let connection_changed = status.has_connection_change();
    let debounce = || {
        decide(
            port,
            kind,
            status,
            Phase::Debounce {
                elapsed: 0,
                connected: None,
            },
        )
    };
    match phase {
        Phase::Changed if !connection_changed => Ok(status.other_change()),
        Phase::Changed => debounce(),
        Phase::Debounce { elapsed, connected } => {
            if !status.is_powered() {
                return Err(PortConnectionError::NotPowered);
            }
            let now = status.is_connected();
            // The connection held still for the whole interval when this read shows what the
            // last one did and the hub saw no change between them.
            if connected == Some(now) && !connection_changed {
                if now {
                    if kind == PortKind::SuperSpeed && status.requires_warm_reset() {
                        next(Stage::WarmReset)
                    } else {
                        next(Stage::Reset)
                    }
                } else {
                    Ok(PortProgress::Empty)
                }
            } else if elapsed >= CONNECTION_DEBOUNCE_TIMEOUT_MILLISECONDS {
                Err(PortConnectionError::ConnectionUnstable)
            } else {
                next(Stage::Wait {
                    milliseconds: CONNECTION_DEBOUNCE_MILLISECONDS,
                    phase: Phase::Debounce {
                        elapsed: elapsed + CONNECTION_DEBOUNCE_MILLISECONDS,
                        connected: Some(now),
                    },
                })
            }
        }
        Phase::Warming { elapsed } => {
            if !status.is_powered() {
                return Err(PortConnectionError::NotPowered);
            }
            if !status.is_connected() {
                Ok(PortProgress::Empty)
            } else if connection_changed {
                debounce()
            } else if status.has_warm_reset_change() {
                // FreeBSD's usbd_req_warm_reset_port clears C_BH_PORT_RESET and then performs the
                // hot reset, so the plan goes on to it.
                next(Stage::Reset)
            } else if elapsed >= WARM_RESET_TIMEOUT_MILLISECONDS {
                Err(PortConnectionError::WarmResetTimedOut)
            } else {
                next(Stage::Wait {
                    milliseconds: RESET_POLL_MILLISECONDS,
                    phase: Phase::Warming {
                        elapsed: elapsed + RESET_POLL_MILLISECONDS,
                    },
                })
            }
        }
        Phase::Resetting { elapsed } => {
            if !status.is_connected() {
                Ok(PortProgress::Empty)
            } else if connection_changed {
                // A device was replugged during the reset: debounce the new connection, and reset
                // the port again if it holds still.
                debounce()
            } else if status.has_reset_change() {
                // The hub sets C_PORT_RESET when the port leaves the Resetting state for Enabled
                // (USB 2.0 section 11.24.2.7.2.5), so the plan waits for that bit alone, as
                // OpenBSD's usbd_reset_port does; the bit is cleared once read, so the plan
                // decides on this read. A hub that sets it with the port disabled has failed the
                // reset.
                match (status.is_enabled(), status.speed()) {
                    (true, Some(speed)) => next(Stage::Recover { speed }),
                    _ => Err(PortConnectionError::NotEnabled),
                }
            } else if elapsed >= RESET_TIMEOUT_MILLISECONDS {
                Err(PortConnectionError::ResetTimedOut)
            } else {
                next(Stage::Wait {
                    milliseconds: RESET_POLL_MILLISECONDS,
                    phase: Phase::Resetting {
                        elapsed: elapsed + RESET_POLL_MILLISECONDS,
                    },
                })
            }
        }
    }
}

mod descriptor;
pub use descriptor::{
    HubDescriptor, OverCurrentProtection, PowerSwitching, StatusChange, StatusChanges,
    SuperSpeedHubDescriptor,
};

mod super_speed;
pub use super_speed::{
    LinkState, SuperSpeedPortChange, SuperSpeedPortStatus, clear_super_speed_port_change,
    get_super_speed_hub_descriptor, set_port_link_state, set_port_warm_reset,
};

#[cfg(test)]
mod tests;

#[cfg(test)]
mod accessor_tests {
    use super::*;

    /// **Each accessor of `Hub` answers the field it is named for**, each held at a value of its own.
    #[test]
    fn the_hub_accessors_answer_their_fields() {
        let value = Hub {
            configuration: 10,
            interface: 17,
            protocol: 24,
            endpoint: 31,
            maximum_packet_size_bytes: 328,
            interval: 45,
        };
        assert_eq!(value.configuration(), 10);
        assert_eq!(value.interface(), 17);
        assert_eq!(value.protocol(), 24);
        assert_eq!(value.endpoint(), 31);
        assert_eq!(value.maximum_packet_size_bytes(), 328);
        assert_eq!(value.interval(), 45);
    }
}
