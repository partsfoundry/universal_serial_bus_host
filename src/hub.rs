//! **The hub, a device class module** (USB 2.0 chapter 11: sections 11.12.4, 11.23 and 11.24).
//!
//! A hub is a device of class 9 whose ports other devices plug into. A host learns how many ports
//! it has from the hub descriptor ([`HubDescriptor`](crate::hub::HubDescriptor)), powers and resets each port with the class
//! requests [`set_port_power`](crate::hub::set_port_power) and [`set_port_reset`](crate::hub::set_port_reset), and reads each port's state with
//! [`get_port_status`](crate::hub::get_port_status) ([`HighSpeedPort`](crate::hub::HighSpeedPort)). It does not poll every port: the hub's one interrupt `IN`
//! endpoint, the status change endpoint, sends a bitmap of the ports whose state changed
//! ([`HubDescriptor::status_changes`](crate::hub::HubDescriptor::status_changes)), and the host reads only those. Each change bit stays set
//! until the host clears it with [`clear_port_change`](crate::hub::clear_port_change) or [`clear_hub_change`](crate::hub::clear_hub_change), so every change is
//! read once and acknowledged once.
//!
//! A device found behind a port is enumerated the way any device is: after the port is reset and
//! enabled, the device answers at address 0, and the host follows the plan of
//! [`crate::enumeration`] at the speed [`HighSpeedPort::speed`](crate::hub::HighSpeedPort::speed) names. This module holds only what
//! chapter 11 adds, including the timing that brings a port to that point. [`power_on_all_ports`](crate::hub::power_on_all_ports)
//! powers the ports. [`HighSpeedPortConnection`](crate::hub::HighSpeedPortConnection) takes one USB 2.0 port from a connection through
//! the debounce, the reset and the reset recovery, and names each request and each wait for the
//! host to carry out; [`SuperSpeedPortConnection`](crate::hub::SuperSpeedPortConnection) does the same for a USB 3 port, warming a link
//! that needs it before the hot reset. Both are plans, and [`PortPlan`](crate::hub::PortPlan) is the trait that writes
//! the steps they share once.
//!
//! Every byte this module parses came from a hub a stranger plugged in, so each parser checks the
//! length before it reads and refuses with an error that names what was wrong. The error is a
//! [`HubError`](crate::hub::HubError) for the configuration and the hub descriptor, a [`StatusReplyError`](crate::hub::StatusReplyError) for a
//! `GET_STATUS` reply and a [`StatusChangeBitmapError`](crate::hub::StatusChangeBitmapError) for the status change bitmap. Bits the
//! specification reserves are refused too, rather than read as something they are not.

//! # One type for each port layout
//!
//! A descriptor's dependence on speed is length: the `SuperSpeed` endpoint companion and the binary
//! object store change what a configuration holds, while the eighteen leading bytes of a device
//! descriptor mean the same at every speed, so [`crate::descriptor`] keeps one `Speed` with
//! optional accessors. A port status word's dependence on speed is meaning: bit 9 is
//! `PORT_LOW_SPEED` in USB 2.0 Table 11-21 and Port Power in USB 3.2 Table 10-13, and bits 8:5
//! are the link state in the second. So the two layouts are two types, [`HighSpeedPort`](crate::hub::HighSpeedPort) and
//! [`SuperSpeedPort`](crate::hub::SuperSpeedPort), and a word of the other layout is refused rather than reinterpreted.
//!
//! That is not an inconsistency with the descriptor: one type per layout is what makes the second
//! difference a compile-time fact instead of a documented precondition. A later reader who finds
//! the two treatments inconsistent should change neither before reading this paragraph.

//! # Transaction translators
//!
//! A high-speed hub carries a full-speed or low-speed device's traffic through a transaction
//! translator (TT). [`Hub::protocol`](crate::hub::Hub::protocol) says how many translators the hub offers,
//! [`HubDescriptor::transaction_translator_think_time_bit_times`](crate::hub::HubDescriptor::transaction_translator_think_time_bit_times) how long each needs between
//! transactions, and [`HighSpeedPort::speed`](crate::hub::HighSpeedPort::speed) which devices need one. A hub with one translator per
//! port offers it at an alternate setting with protocol 2, and
//! [`select_multiple_transaction_translators`](crate::hub::select_multiple_transaction_translators) builds the `SET_INTERFACE` that selects it.
//!
//! Three requests keep a translator working. [`clear_transaction_translator_buffer`](crate::hub::clear_transaction_translator_buffer) clears the
//! buffer of one bulk or control endpoint after a split transaction failed, before the host retries
//! it or clears the endpoint's halt (USB 2.0 section 11.17.5). [`reset_transaction_translator`](crate::hub::reset_transaction_translator)
//! returns the whole translator to the state it had just after the hub was configured, when
//! clearing one buffer is not enough (section 11.24.2.9). [`get_transaction_translator_state`](crate::hub::get_transaction_translator_state)
//! reads the translator's internal state for debugging, after the host stopped it with `STOP_TT`
//! (sections 11.24.2.8 and 11.24.2.11). This module builds no `STOP_TT`, and it does not schedule
//! split transactions; the host controller does.
//!
//! Power budgeting is the host's, and so is keeping time: a plan says how long to wait, and the
//! host waits.

use core::num::NonZeroU8;

use crate::descriptor::{
    ConfigurationWalk, DescriptorError, DeviceDescriptor, Speed, TransferType, WalkedDescriptor,
};
use crate::device_state::MAXIMUM_BUS_ADDRESS;
use crate::request::{
    CLEAR_FEATURE, Direction, GET_DESCRIPTOR, GET_STATUS, Recipient, RequestKind, RequestType,
    SET_FEATURE, SetupPacket,
};

/// The hub class code (USB 2.0 section 11.23.1): `bDeviceClass` of a hub's device descriptor and
/// `bInterfaceClass` of its interface.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const CLASS_HUB: u8 = 9;
/// The hub's interface subclass (USB 2.0 section 11.23.1). Chapter 11 defines no other.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const SUBCLASS_HUB: u8 = 0;
/// The protocol of a full-speed hub (USB 2.0 section 11.23.1), which has no transaction
/// translator.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const PROTOCOL_FULL_SPEED_HUB: u8 = 0;
/// The protocol of a high-speed hub with one transaction translator shared by all its ports (USB
/// 2.0 section 11.23.1).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "single TT")]
pub const PROTOCOL_SINGLE_TRANSACTION_TRANSLATOR: u8 = 1;
/// The protocol of a high-speed hub with one transaction translator per port (USB 2.0 section
/// 11.23.1), offered at alternate setting 1 of its interface.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "multiple TT")]
pub const PROTOCOL_MULTIPLE_TRANSACTION_TRANSLATORS: u8 = 2;
/// The `bDeviceProtocol` of a `SuperSpeed` hub function (USB 3.2 section 10.15.1, page 432).
///
/// This is a `bDeviceProtocol` value in a device descriptor, not a `bInterfaceProtocol` value:
/// [`PROTOCOL_FULL_SPEED_HUB`], [`PROTOCOL_SINGLE_TRANSACTION_TRANSLATOR`] and
/// [`PROTOCOL_MULTIPLE_TRANSACTION_TRANSLATORS`] are the `bInterfaceProtocol` values that
/// [`Hub::protocol`] reads, and 3 is invalid there. On a `SuperSpeed` function the interface
/// protocol is 0, the same value [`PROTOCOL_FULL_SPEED_HUB`] carries. FreeBSD names the same value
/// `UDPROTO_SSHUB` (`sys/dev/usb/usb.h`).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const PROTOCOL_SUPER_SPEED_HUB: u8 = 3;

/// `bDescriptorType` of the hub descriptor (USB 2.0 Table 11-13).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const HUB_DESCRIPTOR_TYPE: u8 = 0x29;
/// `bDescriptorType` of the USB 3 hub descriptor (USB 3.2 section 10.15.2.1), which
/// [`SuperSpeedHubDescriptor::parse`] reads and [`HubDescriptor::parse`] refuses as
/// [`DescriptorError::NotThatDescriptor`].
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const SUPER_SPEED_HUB_DESCRIPTOR_TYPE: u8 = 0x2a;
/// How many bytes of the hub descriptor come before its first bitmap (USB 2.0 Table 11-13):
/// `bDescLength`, `bDescriptorType`, `bNbrPorts`, `wHubCharacteristics`, `bPwrOn2PwrGood` and
/// `bHubContrCurrent`.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const HUB_DESCRIPTOR_HEADER_BYTES: usize = 7;
/// The most bytes a hub descriptor can hold (USB 2.0 Table 11-13): the header, then two bitmaps
/// of 32 bytes each for a hub of 255 ports. A host that asks for this many with
/// [`get_hub_descriptor`] gets the whole descriptor of any hub in one request.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const MAXIMUM_HUB_DESCRIPTOR_BYTES: u16 = 7 + 32 + 32;
/// How many bytes the USB 3 hub descriptor holds (USB 3.2 section 10.15.2.1): the USB 2.0
/// header, then `bHubHdrDecLat`, `wHubDelay` and a two-byte `DeviceRemovable` bitmap.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const SUPER_SPEED_HUB_DESCRIPTOR_BYTES: usize = 12;
/// The most ports a USB 3 hub descriptor can describe: the two `DeviceRemovable` bytes hold a
/// reserved bit and one bit for each port (USB 3.2 section 10.15.2.1).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const MAXIMUM_SUPER_SPEED_PORTS: u8 = 15;
/// How many bytes a hub's or a port's `GET_STATUS` reply holds (USB 2.0 sections 11.24.2.6 and
/// 11.24.2.7): the status word, then the change word.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const STATUS_REPLY_BYTES: usize = 4;

/// The class request `CLEAR_TT_BUFFER` (USB 2.0 Table 11-16, section 11.24.2.3), which
/// [`clear_transaction_translator_buffer`] builds.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CLEAR_TT_BUFFER")]
pub const CLEAR_TRANSACTION_TRANSLATOR_BUFFER: u8 = 8;
/// The class request `RESET_TT` (USB 2.0 Table 11-16, section 11.24.2.9), which
/// [`reset_transaction_translator`] builds.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "RESET_TT")]
pub const RESET_TRANSACTION_TRANSLATOR: u8 = 9;
/// The class request `GET_TT_STATE` (USB 2.0 Table 11-16, section 11.24.2.8), which
/// [`get_transaction_translator_state`] builds.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "GET_TT_STATE")]
pub const GET_TRANSACTION_TRANSLATOR_STATE: u8 = 10;
/// The class request `STOP_TT` (USB 2.0 Table 11-16, section 11.24.2.11). No function here builds
/// it.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "STOP_TT")]
pub const STOP_TRANSACTION_TRANSLATOR: u8 = 11;
/// The class request `SET_HUB_DEPTH` (USB 3.2 section 10.16.2.9), which [`set_hub_depth`] builds
/// for a USB 3 hub.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "HUB_SET_DEPTH")]
pub const SET_HUB_DEPTH: u8 = 12;

/// The deepest a hub sits: five hubs at most are between a host and a device, and the one on the
/// root port is at depth 0.
const MAXIMUM_HUB_DEPTH: u8 = 4;

/// The `wHubStatus` bits USB 2.0 Table 11-19 defines, Local Power Source (bit 0) and Over-current
/// (bit 1), and the `wHubChange` bits of Table 11-20, which sit at the same places. The rest are
/// reserved.
///
/// USB 3.2 Tables 10-10 and 10-11 define bits 0 and 1 and reserve 2 to 15, the same mask, so
/// [`HubStatus`] is one type for both speeds and is not split into a sibling.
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
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum HubError {
    /// The configuration, or the hub descriptor, was refused as a chapter 9 descriptor: too short
    /// for its layout ([`DescriptorError::Truncated`]), or not a hub descriptor
    /// ([`DescriptorError::NotThatDescriptor`]).
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Descriptor(DescriptorError),
    /// The hub descriptor declares zero ports. No hub has none.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    NoPorts,
    /// The USB 3 hub descriptor declares more ports than its two-byte `DeviceRemovable`
    /// bitmap has bits for.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    SuperSpeedPortsPastMaximum {
        /// How many ports the hub declares.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        ports: u8,
    },
    /// The device descriptor is not class 9, subclass 0 for [`find_super_speed_hub`], or the
    /// configuration has no interface of class 9, subclass 0 at alternate setting 0.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    NoHub,
    /// The device descriptor has class 9, subclass 0 and a `bDeviceProtocol` other than
    /// [`PROTOCOL_SUPER_SPEED_HUB`], so the hub is not a `SuperSpeed` function.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    NotSuperSpeedHub {
        /// The `bDeviceProtocol` the device descriptor carried.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        protocol: u8,
    },
    /// The hub interface has no interrupt `IN` endpoint that can carry a bitmap, so the hub
    /// cannot report a change.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    NoInterruptIn {
        /// The interface that had none.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        interface: u8,
    },
    /// The hub reports a speed this release does not read, so the crate cannot say which port layout
    /// or which hub descriptor its ports have.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    UnknownSpeed {
        /// The speed word the caller gave, which is not one of the four this release knows.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        speed: Speed,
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
            Self::NoPorts => f.write_str("hub descriptor declares no ports"),
            Self::SuperSpeedPortsPastMaximum { ports } => write!(
                f,
                "a USB 3 hub descriptor declares {ports} ports, past the bitmap's {MAXIMUM_SUPER_SPEED_PORTS}"
            ),
            Self::NoHub => f.write_str("no hub interface in the configuration"),
            Self::NotSuperSpeedHub { protocol } => write!(
                f,
                "hub device protocol {protocol} is not {PROTOCOL_SUPER_SPEED_HUB}, the SuperSpeed hub value"
            ),
            Self::NoInterruptIn { interface } => {
                write!(f, "hub interface {interface} has no interrupt in endpoint")
            }
            Self::UnknownSpeed { speed } => {
                write!(
                    f,
                    "hub at speed {speed:?}, which this release does not read"
                )
            }
        }
    }
}

/// A chapter 9 refusal prints as its own refusal, so `source` is `None` for every variant and the
/// message is not printed twice.
impl core::error::Error for HubError {}

/// **Why a hub's or a port's `GET_STATUS` reply was refused**, from [`HighSpeedPort::parse`] and
/// [`HubStatus::parse`].
///
/// A later release may add a refusal, or a field to one, so a `match` on it ends in a wildcard
/// arm and a pattern on a variant's fields ends in `..`.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum StatusReplyError {
    /// The reply is shorter than its four bytes.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    Truncated {
        /// How many bytes arrived.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        received_length_bytes: usize,
    },
    /// The reply sets a bit the specification reserves, in the status word, the change word or
    /// both. Both words are given as the hub sent them.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    ReservedBits {
        /// The first word of the reply, `wHubStatus` or `wPortStatus`.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        status_word: u16,
        /// The second word of the reply, `wHubChange` or `wPortChange`.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        change_word: u16,
    },
    /// A USB 3 port's `wPortStatus` holds a reserved link state: 12 to 15 (USB 3.2 Table 10-13).
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    ReservedLinkState {
        /// The link state as the status word's bits 8:5 held it.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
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
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum StatusChangeBitmapError {
    /// The bitmap holds fewer bytes than one bit for the hub and one for each port needs.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    Truncated {
        /// How many bytes arrived.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        received_length_bytes: usize,
        /// How many the hub's port count needs.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        bitmap_size_bytes: usize,
    },
    /// The bitmap sets a bit past the hub's last port, naming a port the hub does not have.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    PortPastCount {
        /// The port the bit names.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        port: u8,
        /// How many ports the hub descriptor declares.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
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
/// hub and the host controller's endpoint. Only [`find_hub`] and [`find_super_speed_hub`] build
/// one, so every value describes an endpoint a device sent, and
/// its fields are private, each read through a method named for it.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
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
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn configuration_value(&self) -> u8 {
        self.configuration
    }

    /// The hub interface's number.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn interface(&self) -> u8 {
        self.interface
    }

    /// `bInterfaceProtocol` at alternate setting 0: [`PROTOCOL_FULL_SPEED_HUB`] or
    /// [`PROTOCOL_SINGLE_TRANSACTION_TRANSLATOR`]. A hub with a translator per port offers
    /// [`PROTOCOL_MULTIPLE_TRANSACTION_TRANSLATORS`] at another alternate setting, which
    /// [`select_multiple_transaction_translators`] selects.
    ///
    /// On a `SuperSpeed` function the interface protocol is 0, the same value
    /// [`PROTOCOL_FULL_SPEED_HUB`] carries, so the answer is 0 and names nothing: a caller must not
    /// read a hub's protocol without also reading its speed. [`find_super_speed_hub`] is how a
    /// caller knows that a hub is a `SuperSpeed` function, and [`PROTOCOL_SUPER_SPEED_HUB`] is its
    /// `bDeviceProtocol`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn protocol(&self) -> u8 {
        self.protocol
    }

    /// The status change endpoint's number and direction (`0x81` for endpoint 1 `IN`). The
    /// reserved bits 6:4 of `bEndpointAddress` are cleared.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn endpoint(&self) -> u8 {
        self.endpoint
    }

    /// The endpoint's packet size in bytes (`wMaxPacketSize` bits 10:0); at least 1.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn maximum_packet_size_bytes(&self) -> u16 {
        self.maximum_packet_size_bytes
    }

    /// `bInterval` as the device sent it.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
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
/// [`HubError::NoHub`]. [`find_super_speed_hub`] is the sibling that also reads the device
/// descriptor and accepts only a `SuperSpeed` hub function.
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
/// assert_eq!((hub.configuration_value(), hub.interface(), hub.endpoint()), (1, 0, 0x81));
/// assert_eq!((hub.maximum_packet_size_bytes(), hub.interval()), (2, 0xff));
/// # Ok(())
/// # }
/// ```
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub fn find_hub(configuration: &[u8]) -> Result<Hub, HubError> {
    hub_status_change_endpoint(configuration)
}

/// **Find a `SuperSpeed` hub's status change endpoint** (USB 3.2 section 10.15.1): the first
/// endpoint, in the order the device sent them, that is interrupt `IN`, numbered above 0, at least
/// one byte wide, and beneath an interface of class 9, subclass 0 at alternate setting 0. The
/// device descriptor must name a hub function that claims `SuperSpeed`, and this function checks
/// that claim before it reads a configuration byte. The walk and the endpoint match are
/// [`find_hub`]'s.
///
/// # Errors
///
/// [`HubError::NoHub`] when `device`'s class and subclass are not [`CLASS_HUB`] and
/// [`SUBCLASS_HUB`], [`HubError::NotSuperSpeedHub`] when `device`'s protocol is not
/// [`PROTOCOL_SUPER_SPEED_HUB`], [`HubError::Descriptor`] for what [`ConfigurationWalk`] refuses
/// before the endpoint is found, and with none found [`HubError::NoInterruptIn`] if a hub
/// interface came first, else [`HubError::NoHub`].
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub fn find_super_speed_hub(
    device: &DeviceDescriptor,
    configuration: &[u8],
) -> Result<Hub, HubError> {
    if device.class() != CLASS_HUB || device.subclass() != SUBCLASS_HUB {
        return Err(HubError::NoHub);
    }
    if device.protocol() != PROTOCOL_SUPER_SPEED_HUB {
        return Err(HubError::NotSuperSpeedHub {
            protocol: device.protocol(),
        });
    }
    hub_status_change_endpoint(configuration)
}

/// Match the hub's status change endpoint in `configuration`, the walk [`find_hub`] and
/// [`find_super_speed_hub`] share.
fn hub_status_change_endpoint(configuration: &[u8]) -> Result<Hub, HubError> {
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
                    configuration: header.configuration_value(),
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

/// **A change bit of the hub itself** (USB 2.0 Table 11-20): each stays set until the host clears
/// it with [`clear_hub_change`].
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HubChange {
    /// `C_HUB_LOCAL_POWER`, bit 0: the hub's local power supply came or went.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    LocalPower,
    /// `C_HUB_OVER_CURRENT`, bit 1: the hub's over-current state changed.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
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
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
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
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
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
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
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
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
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
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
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
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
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
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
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

/// **`GetHubDescriptor`, at most `length_bytes` bytes** (USB 2.0 section 11.24.2.5): the hub
/// class's own `GET_DESCRIPTOR`, sent to the device as a class request with the hub descriptor's
/// type in `wValue`. A hub answers with fewer bytes when its descriptor is shorter, and
/// [`MAXIMUM_HUB_DESCRIPTOR_BYTES`] holds the descriptor of any hub.
///
/// # Examples
///
/// ```
/// use universal_serial_bus_host::hub::get_hub_descriptor;
///
/// assert_eq!(get_hub_descriptor(15).to_le_bytes(), [0xa0, 6, 0, 0x29, 0, 0, 15, 0]);
/// ```
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "GetHubDescriptor")]
pub const fn get_hub_descriptor(length_bytes: u16) -> SetupPacket {
    SetupPacket {
        request_type: to_hub(Direction::DeviceToHost),
        request: GET_DESCRIPTOR,
        value: (HUB_DESCRIPTOR_TYPE as u16) << 8,
        index: 0,
        length_bytes,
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
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "GetHubStatus")]
pub const fn get_hub_status() -> SetupPacket {
    SetupPacket {
        request_type: to_hub(Direction::DeviceToHost),
        request: GET_STATUS,
        value: 0,
        index: 0,
        length_bytes: STATUS_REPLY_BYTES as u16,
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
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "ClearHubFeature")]
pub const fn clear_hub_change(change: HubChange) -> SetupPacket {
    SetupPacket {
        request_type: to_hub(Direction::HostToDevice),
        request: CLEAR_FEATURE,
        value: change.selector(),
        index: 0,
        length_bytes: 0,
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
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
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
        length_bytes: 0,
    })
}

/// **Select one transaction translator per port** (USB 2.0 section 11.23.1): the `SET_INTERFACE`
/// that selects the hub interface's alternate setting with protocol
/// [`PROTOCOL_MULTIPLE_TRANSACTION_TRANSLATORS`], or `None` when the configuration offers no such
/// alternate setting. A host sends the request after `SET_CONFIGURATION`, before it drives a
/// translator; each `wIndex` of [`clear_transaction_translator_buffer`],
/// [`reset_transaction_translator`] and [`get_transaction_translator_state`] then names the
/// downstream port whose translator carries the traffic. A hub of one translator or a full-speed
/// hub needs no request, and a port number of 1 reaches its only translator.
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
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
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
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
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
        length_bytes: 0,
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
/// [`clear_transaction_translator_buffer`] did not free the buffer the host needs, so the endpoint
/// behind it cannot carry traffic. A host may also reset the translator of a device it is
/// resetting when that device shares the translator with no other full-speed or low-speed device
/// (FreeBSD's `usbd_req_reset_tt` does). The reset covers the translator alone: the hub's ports and
/// the devices on them keep working, so no new enumeration follows. It is the only standardized
/// way to restart a translator after `STOP_TT` (section 11.24.2.11).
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
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "RESET_TT")]
pub const fn reset_transaction_translator(translator_port: NonZeroU8) -> SetupPacket {
    SetupPacket {
        request_type: to_port(Direction::HostToDevice),
        request: RESET_TRANSACTION_TRANSLATOR,
        value: 0,
        index: translator_port.get() as u16,
        length_bytes: 0,
    }
}

/// **`GET_TT_STATE` of a translator** (USB 2.0 section 11.24.2.8): asks for the translator's
/// internal state, at most `length_bytes` bytes. The reply's first four bytes are
/// `TT_Return_Flags`, of which bits 15:0 are reserved and zero and bits 31:16 are vendor specific;
/// the rest is vendor specific.
///
/// **When to send it:** for debugging, and only after `STOP_TT` (section 11.24.2.11) has stopped
/// the translator, since a translator processes this request only then. This module builds no
/// `STOP_TT`. A host recovers a translator with [`clear_transaction_translator_buffer`] or
/// [`reset_transaction_translator`], not with this request.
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
/// assert_eq!(
///     get_transaction_translator_state(port, 4).to_le_bytes(),
///     [0xa3, 0x0a, 0, 0, 3, 0, 4, 0]
/// );
/// ```
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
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
        length_bytes,
    }
}

/// **`GetPortStatus` of `port`** (USB 2.0 section 11.24.2.7): the port's status and changes, four
/// bytes that [`HighSpeedPort::parse`] reads.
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
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "GetPortStatus")]
pub const fn get_port_status(port: NonZeroU8) -> SetupPacket {
    SetupPacket {
        request_type: to_port(Direction::DeviceToHost),
        request: GET_STATUS,
        value: 0,
        index: port.get() as u16,
        length_bytes: STATUS_REPLY_BYTES as u16,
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
        length_bytes: 0,
    }
}

/// `ClearPortFeature` of `selector` on `port`, private as [`set_port_feature`] is.
const fn clear_port_feature(port: NonZeroU8, selector: u16) -> SetupPacket {
    SetupPacket {
        request_type: to_port(Direction::HostToDevice),
        request: CLEAR_FEATURE,
        value: selector,
        index: port.get() as u16,
        length_bytes: 0,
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
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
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
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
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
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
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
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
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
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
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
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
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
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "ClearPortFeature")]
pub const fn clear_port_change(port: NonZeroU8, change: PortChange) -> SetupPacket {
    clear_port_feature(port, change.selector())
}

mod port;
pub use port::{HighSpeedPort, Port, PortChange, PortStatusLayout};
pub(crate) use port::{PORT_CONNECTION, PORT_ENABLE, PORT_OVER_CURRENT, PORT_RESET};

mod descriptor;
pub use descriptor::{
    HubDescriptor, HubDescriptors, OverCurrentProtection, PowerSwitching, StatusChange,
    StatusChanges, SuperSpeedHubDescriptor, SuperSpeedPowerSwitching, parse_hub_descriptor,
};

mod port_connection;
pub use port_connection::{
    CONNECTION_DEBOUNCE_MILLISECONDS, CONNECTION_DEBOUNCE_TIMEOUT_MILLISECONDS,
    HighSpeedPortConnection, HighSpeedPortProgress, PortAction, PortConnectionError, PortPlan,
    RESET_POLL_MILLISECONDS, RESET_RECOVERY_MILLISECONDS, RESET_TIMEOUT_MILLISECONDS,
    SuperSpeedPortConnection, SuperSpeedPortProgress, WARM_RESET_TIMEOUT_MILLISECONDS,
    power_on_all_ports, power_on_all_super_speed_ports,
};
#[cfg(kani)]
pub(crate) use port_connection::{Phase, Stage};

mod super_speed;
pub use super_speed::{
    LinkState, SuperSpeedPort, SuperSpeedPortChange, clear_super_speed_port_change,
    get_super_speed_hub_descriptor, set_port_link_state, set_port_warm_reset,
};

#[cfg(test)]
mod tests;

#[cfg(test)]
mod super_speed_tests;

#[cfg(test)]
mod plan_tests;

#[cfg(test)]
mod port_tests;

#[cfg(test)]
mod accessor_tests {
    use super::*;

    /// **Each accessor of `Hub` answers its field**, each held at a value of its own.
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
        assert_eq!(value.configuration_value(), 10);
        assert_eq!(value.interface(), 17);
        assert_eq!(value.protocol(), 24);
        assert_eq!(value.endpoint(), 31);
        assert_eq!(value.maximum_packet_size_bytes(), 328);
        assert_eq!(value.interval(), 45);
    }
}
