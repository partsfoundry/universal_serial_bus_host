//! The class requests of an Ethernet control model (ECM) or network control model (NCM)
//! function: the statistic selectors of ECM 1.2 table 9 and the setup packets ECM 1.2 table 6 and
//! NCM 1.0 table 7-2 lay out.

use crate::request::{Direction, Recipient, RequestKind, RequestType, SetupPacket};

use super::networking::PacketFilter;

use super::{
    GET_CRC_MODE, GET_ETHERNET_STATISTIC, GET_MAXIMUM_DATAGRAM_SIZE, GET_NETWORK_ADDRESS,
    GET_TRANSFER_BLOCK_FORMAT, GET_TRANSFER_BLOCK_INPUT_SIZE, GET_TRANSFER_BLOCK_PARAMETERS,
    SET_CRC_MODE, SET_ETHERNET_PACKET_FILTER, SET_MAXIMUM_DATAGRAM_SIZE, SET_NETWORK_ADDRESS,
    SET_TRANSFER_BLOCK_FORMAT, SET_TRANSFER_BLOCK_INPUT_SIZE, TRANSFER_BLOCK_INPUT_SIZE_BYTES,
    TRANSFER_BLOCK_PARAMETERS_BYTES,
};

/// Feature selector `XMIT_OK` of `GET_ETHERNET_STATISTIC` (ECM 1.2 section 6.2.5, table 9):
/// frames transmitted without errors.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "XMIT_OK")]
pub const ETHERNET_STATISTIC_TRANSMIT_OK: u8 = 0x01;
/// Feature selector `RCV_OK`: frames received without errors.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "RCV_OK")]
pub const ETHERNET_STATISTIC_RECEIVE_OK: u8 = 0x02;
/// Feature selector `XMIT_ERROR`: frames not transmitted, or transmitted with errors.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "XMIT_ERROR")]
pub const ETHERNET_STATISTIC_TRANSMIT_ERROR: u8 = 0x03;
/// Feature selector `RCV_ERROR`: frames received with errors.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "RCV_ERROR")]
pub const ETHERNET_STATISTIC_RECEIVE_ERROR: u8 = 0x04;
/// Feature selector `RCV_NO_BUFFER`: frames missed, no buffers.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "RCV_NO_BUFFER")]
pub const ETHERNET_STATISTIC_RECEIVE_NO_BUFFER: u8 = 0x05;
/// Feature selector `DIRECTED_BYTES_XMIT`: directed bytes transmitted without errors.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "DIRECTED_BYTES_XMIT")]
pub const ETHERNET_STATISTIC_DIRECTED_BYTES_TRANSMIT: u8 = 0x06;
/// Feature selector `DIRECTED_FRAMES_XMIT`: directed frames transmitted without errors.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "DIRECTED_FRAMES_XMIT")]
pub const ETHERNET_STATISTIC_DIRECTED_FRAMES_TRANSMIT: u8 = 0x07;
/// Feature selector `MULTICAST_BYTES_XMIT`: multicast bytes transmitted without errors.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "MULTICAST_BYTES_XMIT")]
pub const ETHERNET_STATISTIC_MULTICAST_BYTES_TRANSMIT: u8 = 0x08;
/// Feature selector `MULTICAST_FRAMES_XMIT`: multicast frames transmitted without errors.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "MULTICAST_FRAMES_XMIT")]
pub const ETHERNET_STATISTIC_MULTICAST_FRAMES_TRANSMIT: u8 = 0x09;
/// Feature selector `BROADCAST_BYTES_XMIT`: broadcast bytes transmitted without errors.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "BROADCAST_BYTES_XMIT")]
pub const ETHERNET_STATISTIC_BROADCAST_BYTES_TRANSMIT: u8 = 0x0a;
/// Feature selector `BROADCAST_FRAMES_XMIT`: broadcast frames transmitted without errors.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "BROADCAST_FRAMES_XMIT")]
pub const ETHERNET_STATISTIC_BROADCAST_FRAMES_TRANSMIT: u8 = 0x0b;
/// Feature selector `DIRECTED_BYTES_RCV`: directed bytes received without errors.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "DIRECTED_BYTES_RCV")]
pub const ETHERNET_STATISTIC_DIRECTED_BYTES_RECEIVE: u8 = 0x0c;
/// Feature selector `DIRECTED_FRAMES_RCV`: directed frames received without errors.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "DIRECTED_FRAMES_RCV")]
pub const ETHERNET_STATISTIC_DIRECTED_FRAMES_RECEIVE: u8 = 0x0d;
/// Feature selector `MULTICAST_BYTES_RCV`: multicast bytes received without errors.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "MULTICAST_BYTES_RCV")]
pub const ETHERNET_STATISTIC_MULTICAST_BYTES_RECEIVE: u8 = 0x0e;
/// Feature selector `MULTICAST_FRAMES_RCV`: multicast frames received without errors.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "MULTICAST_FRAMES_RCV")]
pub const ETHERNET_STATISTIC_MULTICAST_FRAMES_RECEIVE: u8 = 0x0f;
/// Feature selector `BROADCAST_BYTES_RCV`: broadcast bytes received without errors.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "BROADCAST_BYTES_RCV")]
pub const ETHERNET_STATISTIC_BROADCAST_BYTES_RECEIVE: u8 = 0x10;
/// Feature selector `BROADCAST_FRAMES_RCV`: broadcast frames received without errors.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "BROADCAST_FRAMES_RCV")]
pub const ETHERNET_STATISTIC_BROADCAST_FRAMES_RECEIVE: u8 = 0x11;
/// Feature selector `RCV_CRC_ERROR`: frames received with a cyclic redundancy check (CRC) or
/// frame check sequence (FCS) error.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "RCV_CRC_ERROR")]
pub const ETHERNET_STATISTIC_RECEIVE_CRC_ERROR: u8 = 0x12;
/// Feature selector `TRANSMIT_QUEUE_LENGTH`: the depth of the transmit queue. ECM 1.2 does not fix
/// the unit of the count.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "TRANSMIT_QUEUE_LENGTH")]
pub const ETHERNET_STATISTIC_TRANSMIT_QUEUE_DEPTH: u8 = 0x13;
/// Feature selector `RCV_ERROR_ALIGNMENT`: frames received with alignment error.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "RCV_ERROR_ALIGNMENT")]
pub const ETHERNET_STATISTIC_RECEIVE_ERROR_ALIGNMENT: u8 = 0x14;
/// Feature selector `XMIT_ONE_COLLISION`: frames transmitted with one collision.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "XMIT_ONE_COLLISION")]
pub const ETHERNET_STATISTIC_TRANSMIT_ONE_COLLISION: u8 = 0x15;
/// Feature selector `XMIT_MORE_COLLISIONS`: frames transmitted with more than one collision.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "XMIT_MORE_COLLISIONS")]
pub const ETHERNET_STATISTIC_TRANSMIT_MORE_COLLISIONS: u8 = 0x16;
/// Feature selector `XMIT_DEFERRED`: frames transmitted after deferral.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "XMIT_DEFERRED")]
pub const ETHERNET_STATISTIC_TRANSMIT_DEFERRED: u8 = 0x17;
/// Feature selector `XMIT_MAX_COLLISIONS`: frames not transmitted due to collisions.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "XMIT_MAX_COLLISIONS")]
pub const ETHERNET_STATISTIC_TRANSMIT_MAXIMUM_COLLISIONS: u8 = 0x18;
/// Feature selector `RCV_OVERRUN`: frames not received due to overrun.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "RCV_OVERRUN")]
pub const ETHERNET_STATISTIC_RECEIVE_OVERRUN: u8 = 0x19;
/// Feature selector `XMIT_UNDERRUN`: frames not transmitted due to underrun.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "XMIT_UNDERRUN")]
pub const ETHERNET_STATISTIC_TRANSMIT_UNDERRUN: u8 = 0x1a;
/// Feature selector `XMIT_HEARTBEAT_FAILURE`: frames transmitted with heartbeat failure.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "XMIT_HEARTBEAT_FAILURE")]
pub const ETHERNET_STATISTIC_TRANSMIT_HEARTBEAT_FAILURE: u8 = 0x1b;
/// Feature selector `XMIT_TIMES_CRS_LOST`: times the carrier sense signal was lost during
/// transmission.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "XMIT_TIMES_CRS_LOST")]
pub const ETHERNET_STATISTIC_TRANSMIT_TIMES_CARRIER_SENSE_LOST: u8 = 0x1c;
/// Feature selector `XMIT_LATE_COLLISIONS`: late collisions detected.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "XMIT_LATE_COLLISIONS")]
pub const ETHERNET_STATISTIC_TRANSMIT_LATE_COLLISIONS: u8 = 0x1d;

/// **`SET_ETHERNET_PACKET_FILTER`, on the communications interface `interface`** (ECM 1.2
/// section 6.2.4): `filter` is a bitmap of the [`PACKET_TYPE_`](super::PACKET_TYPE_PROMISCUOUS)
/// bits, and the device accepts exactly the frames those bits name.
///
/// # Examples
///
/// A host that wants every frame sets the promiscuous bit:
/// ```
/// use universal_serial_bus_host::ethernet_device::{
///     PACKET_TYPE_PROMISCUOUS, set_ethernet_packet_filter,
/// };
///
/// assert_eq!(
///     set_ethernet_packet_filter(0, PACKET_TYPE_PROMISCUOUS).to_le_bytes(),
///     [0x21, 0x43, 1, 0, 0, 0, 0, 0]
/// );
/// ```
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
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
        length_bytes: 0,
    }
}

/// **`SET_ETHERNET_PACKET_FILTER` on `interface` from a typed [`PacketFilter`]** (ECM 1.2 section
/// 6.2.4): the bytes are exactly those of [`set_ethernet_packet_filter`].
///
/// # Examples
///
/// ```
/// use universal_serial_bus_host::ethernet_device::{PacketFilter, PacketType, set_packet_filter};
/// assert_eq!(
///     set_packet_filter(0, PacketFilter::new().with(PacketType::Directed)).to_le_bytes(),
///     [0x21, 0x43, 4, 0, 0, 0, 0, 0]
/// );
/// ```
///
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const fn set_packet_filter(interface: u8, filter: PacketFilter) -> SetupPacket {
    set_ethernet_packet_filter(interface, filter.to_bits())
}

/// **`GET_ETHERNET_STATISTIC`, on the communications interface `interface`** (ECM 1.2 section
/// 6.2.5): `selector` is one of the
/// [`ETHERNET_STATISTIC_`](ETHERNET_STATISTIC_TRANSMIT_OK) feature selectors, and the device
/// answers a 32-bit unsigned count of matching frames.
///
/// # Examples
///
/// Ask for the frames the device transmitted without errors:
/// ```
/// use universal_serial_bus_host::ethernet_device::{
///     ETHERNET_STATISTIC_TRANSMIT_OK, get_ethernet_statistic,
/// };
///
/// assert_eq!(
///     get_ethernet_statistic(0, ETHERNET_STATISTIC_TRANSMIT_OK).to_le_bytes(),
///     [0xa1, 0x44, 1, 0, 0, 0, 4, 0]
/// );
/// ```
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "GET_ETHERNET_STATISTIC")]
pub const fn get_ethernet_statistic(interface: u8, selector: u8) -> SetupPacket {
    SetupPacket {
        request_type: RequestType::new(
            Direction::DeviceToHost,
            RequestKind::Class,
            Recipient::Interface,
        ),
        request: GET_ETHERNET_STATISTIC,
        value: selector as u16,
        index: interface as u16,
        length_bytes: 4,
    }
}

/// **`GET_NTB_PARAMETERS`, on the communications interface `interface`** (NCM 1.0 section
/// 7.2.1): the device answers the 28 bytes
/// [`TransferBlockParameters::parse`](super::TransferBlockParameters::parse) reads. A host asks
/// before it selects the data interface's alternate setting with the bulk pair.
///
/// # Examples
///
/// ```
/// use universal_serial_bus_host::ethernet_device::get_transfer_block_parameters;
///
/// assert_eq!(
///     get_transfer_block_parameters(0).to_le_bytes(),
///     [0xa1, 0x80, 0, 0, 0, 0, 28, 0]
/// );
/// ```
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "GET_NTB_PARAMETERS")]
pub const fn get_transfer_block_parameters(interface: u8) -> SetupPacket {
    SetupPacket {
        request_type: RequestType::new(
            Direction::DeviceToHost,
            RequestKind::Class,
            Recipient::Interface,
        ),
        request: GET_TRANSFER_BLOCK_PARAMETERS,
        value: 0,
        index: interface as u16,
        length_bytes: TRANSFER_BLOCK_PARAMETERS_BYTES as u16,
    }
}

/// **`GET_NET_ADDRESS`, on the communications interface `interface`** (NCM 1.0 section 7.2.2):
/// the device answers six bytes, its current 48-bit station address in network byte order.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "GET_NET_ADDRESS")]
pub const fn get_network_address(interface: u8) -> SetupPacket {
    SetupPacket {
        request_type: RequestType::new(
            Direction::DeviceToHost,
            RequestKind::Class,
            Recipient::Interface,
        ),
        request: GET_NETWORK_ADDRESS,
        value: 0,
        index: interface as u16,
        length_bytes: 6,
    }
}

/// **`SET_NET_ADDRESS`, on the communications interface `interface`** (NCM 1.0 section 7.2.3):
/// six bytes of a new 48-bit station address, in network byte order, follow this setup packet in
/// the data stage.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "SET_NET_ADDRESS")]
pub const fn set_network_address(interface: u8) -> SetupPacket {
    SetupPacket {
        request_type: RequestType::new(
            Direction::HostToDevice,
            RequestKind::Class,
            Recipient::Interface,
        ),
        request: SET_NETWORK_ADDRESS,
        value: 0,
        index: interface as u16,
        length_bytes: 6,
    }
}

/// **`GET_NTB_FORMAT`, on the communications interface `interface`** (NCM 1.0 section 7.2.4): the
/// device answers two bytes, the transfer block format it uses, little endian.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "GET_NTB_FORMAT")]
pub const fn get_transfer_block_format(interface: u8) -> SetupPacket {
    SetupPacket {
        request_type: RequestType::new(
            Direction::DeviceToHost,
            RequestKind::Class,
            Recipient::Interface,
        ),
        request: GET_TRANSFER_BLOCK_FORMAT,
        value: 0,
        index: interface as u16,
        length_bytes: 2,
    }
}

/// **`SET_NTB_FORMAT`, on the communications interface `interface`** (NCM 1.0 section 7.2.5):
/// `format` is [`TRANSFER_BLOCK_FORMAT_16_BIT`](super::TRANSFER_BLOCK_FORMAT_16_BIT) or
/// [`TRANSFER_BLOCK_FORMAT_32_BIT`](super::TRANSFER_BLOCK_FORMAT_32_BIT).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "SET_NTB_FORMAT")]
pub const fn set_transfer_block_format(interface: u8, format: u16) -> SetupPacket {
    SetupPacket {
        request_type: RequestType::new(
            Direction::HostToDevice,
            RequestKind::Class,
            Recipient::Interface,
        ),
        request: SET_TRANSFER_BLOCK_FORMAT,
        value: format,
        index: interface as u16,
        length_bytes: 0,
    }
}

/// **`GET_NTB_INPUT_SIZE`, on the communications interface `interface`** (NCM 1.0 section 7.2.6):
/// the device answers the eight-byte transfer block input size structure. A host that wants only
/// the maximum size asks for four bytes.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "GET_NTB_INPUT_SIZE")]
pub const fn get_transfer_block_input_size(interface: u8) -> SetupPacket {
    SetupPacket {
        request_type: RequestType::new(
            Direction::DeviceToHost,
            RequestKind::Class,
            Recipient::Interface,
        ),
        request: GET_TRANSFER_BLOCK_INPUT_SIZE,
        value: 0,
        index: interface as u16,
        length_bytes: TRANSFER_BLOCK_INPUT_SIZE_BYTES as u16,
    }
}

/// **`SET_NTB_INPUT_SIZE`, on the communications interface `interface`** (NCM 1.0 section 7.2.7):
/// four bytes of `dwNtbInMaxSize`, or eight bytes of the whole input size structure, follow this
/// setup packet in the data stage. The block must be at least 2048 bytes and no larger than the
/// device's `dwNtbInMaxSize` from `GET_NTB_PARAMETERS`.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "SET_NTB_INPUT_SIZE")]
pub const fn set_transfer_block_input_size(interface: u8) -> SetupPacket {
    SetupPacket {
        request_type: RequestType::new(
            Direction::HostToDevice,
            RequestKind::Class,
            Recipient::Interface,
        ),
        request: SET_TRANSFER_BLOCK_INPUT_SIZE,
        value: 0,
        index: interface as u16,
        length_bytes: 4,
    }
}

/// **`GET_MAX_DATAGRAM_SIZE`, on the communications interface `interface`** (NCM 1.0 section
/// 7.2.8): the device answers two bytes, its current maximum datagram size, little endian.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "GET_MAX_DATAGRAM_SIZE")]
pub const fn get_maximum_datagram_size(interface: u8) -> SetupPacket {
    SetupPacket {
        request_type: RequestType::new(
            Direction::DeviceToHost,
            RequestKind::Class,
            Recipient::Interface,
        ),
        request: GET_MAXIMUM_DATAGRAM_SIZE,
        value: 0,
        index: interface as u16,
        length_bytes: 2,
    }
}

/// **`SET_MAX_DATAGRAM_SIZE`, on the communications interface `interface`** (NCM 1.0 section
/// 7.2.9): two bytes of the new maximum datagram size, little endian, follow this setup packet in
/// the data stage. It must be at least 1514 and no larger than `wMaxSegmentSize`.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "SET_MAX_DATAGRAM_SIZE")]
pub const fn set_maximum_datagram_size(interface: u8) -> SetupPacket {
    SetupPacket {
        request_type: RequestType::new(
            Direction::HostToDevice,
            RequestKind::Class,
            Recipient::Interface,
        ),
        request: SET_MAXIMUM_DATAGRAM_SIZE,
        value: 0,
        index: interface as u16,
        length_bytes: 2,
    }
}

/// **`GET_CRC_MODE`, on the communications interface `interface`** (NCM 1.0 section 7.2.10): the
/// device answers two bytes, zero when it appends no cyclic redundancy check (CRC) to a datagram
/// and one when it appends one.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "GET_CRC_MODE")]
pub const fn get_crc_mode(interface: u8) -> SetupPacket {
    SetupPacket {
        request_type: RequestType::new(
            Direction::DeviceToHost,
            RequestKind::Class,
            Recipient::Interface,
        ),
        request: GET_CRC_MODE,
        value: 0,
        index: interface as u16,
        length_bytes: 2,
    }
}

/// **`SET_CRC_MODE`, on the communications interface `interface`** (NCM 1.0 section 7.2.11):
/// `appends_crc` selects whether the function appends a cyclic redundancy check (CRC) to each
/// datagram it formats.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "SET_CRC_MODE")]
pub const fn set_crc_mode(interface: u8, appends_crc: bool) -> SetupPacket {
    SetupPacket {
        request_type: RequestType::new(
            Direction::HostToDevice,
            RequestKind::Class,
            Recipient::Interface,
        ),
        request: SET_CRC_MODE,
        value: appends_crc as u16,
        index: interface as u16,
        length_bytes: 0,
    }
}
