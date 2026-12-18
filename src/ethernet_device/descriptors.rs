//! The functional descriptors of an Ethernet control model (ECM) or network control model (NCM)
//! function: the fields ECM 1.2 table 3 and NCM 1.0 table 6-2 define.

use crate::communications_device::CLASS_SPECIFIC_INTERFACE_DESCRIPTOR_TYPE;
use crate::descriptor::DescriptorError;

use super::{
    ETHERNET_NETWORKING, ETHERNET_NETWORKING_DESCRIPTOR_BYTES, NCM,
    NETWORK_CONTROL_MODEL_DESCRIPTOR_BYTES,
};

/// **The Ethernet networking functional descriptor** (ECM 1.2 section 5.4, table 3): the MAC
/// address string index, the statistics the device collects, the largest frame it carries, its
/// multicast filter count and its power management filter count. Only
/// [`EthernetNetworkingDescriptor::parse`] builds one.
///
/// `iMACAddress` is a string index, so the address itself is not here: read the string
/// descriptor, whose twelve characters are the 48-bit address in network byte order. ECM 1.2
/// says `iMACAddress` can not be zero, but a device may send zero, and this parser keeps the
/// byte it read rather than inventing an index.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "Ethernet Networking Functional Descriptor")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EthernetNetworkingDescriptor {
    /// `bFunctionLength`: how many bytes the descriptor says it holds.
    #[doc(alias = "bFunctionLength")]
    length_bytes: u8,
    /// `iMACAddress`: the string index of the device's 48-bit MAC address.
    #[doc(alias = "iMACAddress")]
    mac_address_string_index: u8,
    /// `bmEthernetStatistics`: one bit for each statistic the device collects, in the order of
    /// table 4. A clear bit means the host keeps the count.
    #[doc(alias = "bmEthernetStatistics")]
    ethernet_statistics: u32,
    /// `wMaxSegmentSize`: the largest segment the device carries, in bytes.
    #[doc(alias = "wMaxSegmentSize")]
    maximum_segment_size_bytes: u16,
    /// `wNumberMCFilters` as the device sent it: bit 15 says the device hashes multicast
    /// addresses, and bits 14:0 count its filters.
    #[doc(alias = "wNumberMCFilters")]
    multicast_filters: u16,
    /// `bNumberPowerFilters`: how many power management pattern filters the device has.
    #[doc(alias = "bNumberPowerFilters")]
    number_of_power_filters: u8,
}

impl EthernetNetworkingDescriptor {
    /// Parse an Ethernet networking functional descriptor: its thirteen bytes (ECM 1.2 section
    /// 5.4, table 3). A buffer longer than the descriptor is accepted and its tail ignored.
    ///
    /// # Errors
    ///
    /// [`DescriptorError::Truncated`] when `bytes` holds fewer bytes than the descriptor's own
    /// `bFunctionLength` or fewer than [`ETHERNET_NETWORKING_DESCRIPTOR_BYTES`], and
    /// [`DescriptorError::NotThatDescriptor`] when `bDescriptorType` is not the class-specific
    /// interface type, `bDescriptorSubtype` is not the Ethernet networking subtype, or
    /// `bFunctionLength` is shorter than the thirteen-byte layout.
    ///
    /// # Examples
    ///
    /// A descriptor that collects two statistics and carries 1514-byte segments, with three
    /// perfect multicast filters:
    ///
    /// ```
    /// use universal_serial_bus_host::ethernet_device::EthernetNetworkingDescriptor;
    ///
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let descriptor = EthernetNetworkingDescriptor::parse(&[
    ///     13, 0x24, 0x0f, 7, 0x03, 0, 0, 0, 0xea, 0x05, 3, 0, 0,
    /// ])?;
    /// assert_eq!(descriptor.mac_address_string_index(), 7);
    /// assert_eq!(descriptor.ethernet_statistics(), 0x0000_0003);
    /// assert_eq!(descriptor.maximum_segment_size_bytes(), 1514);
    /// assert_eq!(descriptor.number_of_multicast_filters(), 3);
    /// assert!(!descriptor.uses_multicast_filter_hashing());
    /// # Ok(())
    /// # }
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn parse(bytes: &[u8]) -> Result<EthernetNetworkingDescriptor, DescriptorError> {
        if bytes.len() < ETHERNET_NETWORKING_DESCRIPTOR_BYTES {
            return Err(DescriptorError::Truncated);
        }
        if bytes[1] != CLASS_SPECIFIC_INTERFACE_DESCRIPTOR_TYPE || bytes[2] != ETHERNET_NETWORKING {
            return Err(DescriptorError::NotThatDescriptor);
        }
        let length_bytes = bytes[0];
        if usize::from(length_bytes) < ETHERNET_NETWORKING_DESCRIPTOR_BYTES {
            return Err(DescriptorError::NotThatDescriptor);
        }
        if bytes.len() < usize::from(length_bytes) {
            return Err(DescriptorError::Truncated);
        }
        Ok(EthernetNetworkingDescriptor {
            length_bytes,
            mac_address_string_index: bytes[3],
            ethernet_statistics: u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]),
            maximum_segment_size_bytes: u16::from_le_bytes([bytes[8], bytes[9]]),
            multicast_filters: u16::from_le_bytes([bytes[10], bytes[11]]),
            number_of_power_filters: bytes[12],
        })
    }

    /// `bFunctionLength`: how many bytes the descriptor says it holds, at least
    /// [`ETHERNET_NETWORKING_DESCRIPTOR_BYTES`].
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "bFunctionLength")]
    #[must_use]
    pub const fn length_bytes(&self) -> u8 {
        self.length_bytes
    }

    /// `iMACAddress`: the string index of the device's 48-bit MAC address. ECM 1.2 says it can
    /// not be zero; the parser keeps a zero a device sends.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "iMACAddress")]
    #[must_use]
    pub const fn mac_address_string_index(&self) -> u8 {
        self.mac_address_string_index
    }

    /// `bmEthernetStatistics`: one bit for each statistic the device collects (ECM 1.2 table 4),
    /// bit 0 `XMIT_OK` through bit 28 `XMIT_LATE_COLLISIONS`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "bmEthernetStatistics")]
    #[must_use]
    pub const fn ethernet_statistics(&self) -> u32 {
        self.ethernet_statistics
    }

    /// `wMaxSegmentSize`: the largest segment the device carries, in bytes.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "wMaxSegmentSize")]
    #[must_use]
    pub const fn maximum_segment_size_bytes(&self) -> u16 {
        self.maximum_segment_size_bytes
    }

    /// `wNumberMCFilters` bits 14:0: how many multicast address filters the device supports,
    /// from 0 to 32767.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "wNumberMCFilters")]
    #[must_use]
    pub const fn number_of_multicast_filters(&self) -> u16 {
        self.multicast_filters & 0x7fff
    }

    /// `wNumberMCFilters` bit 15: the device hashes multicast addresses rather than filtering
    /// them perfectly, so the host qualifies the matches itself.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "wNumberMCFilters")]
    #[must_use]
    pub const fn uses_multicast_filter_hashing(&self) -> bool {
        self.multicast_filters & 0x8000 != 0
    }

    /// `bNumberPowerFilters`: how many power management pattern filters the device has.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "bNumberPowerFilters")]
    #[must_use]
    pub const fn number_of_power_filters(&self) -> u8 {
        self.number_of_power_filters
    }
}

/// **The NCM functional descriptor** (NCM 1.0 section 6.2.1, table 6-2): the specification release
/// the function answers and the capabilities it advertises. Only
/// [`NetworkControlModelDescriptor::parse`] builds one.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "NCM Functional Descriptor")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NetworkControlModelDescriptor {
    /// `bFunctionLength`: how many bytes the descriptor says it holds.
    #[doc(alias = "bFunctionLength")]
    length_bytes: u8,
    /// `bcdNcmVersion`: the release, binary coded decimal, with the implied decimal point
    /// between bits 7 and 8.
    #[doc(alias = "bcdNcmVersion")]
    version_binary_coded_decimal: u16,
    /// `bmNetworkCapabilities`: one bit for each capability the function supports. Bit 0 is
    /// `SET_ETHERNET_PACKET_FILTER`, bit 1 the network address requests, bit 2 the encapsulated
    /// command requests, bit 3 the maximum datagram size requests, bit 4 the CRC mode requests,
    /// bit 5 the eight-byte input size requests, and bit 7 the NCM 1.1 extended capabilities.
    #[doc(alias = "bmNetworkCapabilities")]
    capabilities: u8,
}

impl NetworkControlModelDescriptor {
    /// Parse an NCM functional descriptor: its six bytes (NCM 1.0 section 6.2.1, table 6-2). A
    /// buffer longer than the descriptor is accepted and its tail ignored.
    ///
    /// # Errors
    ///
    /// [`DescriptorError::Truncated`] when `bytes` holds fewer bytes than the descriptor's own
    /// `bFunctionLength` or fewer than [`NETWORK_CONTROL_MODEL_DESCRIPTOR_BYTES`], and
    /// [`DescriptorError::NotThatDescriptor`] when `bDescriptorType` is not the class-specific
    /// interface type, `bDescriptorSubtype` is not the NCM subtype, or `bFunctionLength` is
    /// shorter than the six-byte layout.
    ///
    /// # Examples
    ///
    /// A function of NCM 1.0 that takes the packet filter and the network address requests:
    ///
    /// ```
    /// use universal_serial_bus_host::ethernet_device::NetworkControlModelDescriptor;
    ///
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let descriptor = NetworkControlModelDescriptor::parse(&[6, 0x24, 0x1a, 0x00, 0x01, 0x03])?;
    /// assert_eq!(descriptor.release_binary_coded_decimal(), 0x0100);
    /// assert_eq!(descriptor.capabilities(), 0x03);
    /// # Ok(())
    /// # }
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn parse(bytes: &[u8]) -> Result<NetworkControlModelDescriptor, DescriptorError> {
        if bytes.len() < NETWORK_CONTROL_MODEL_DESCRIPTOR_BYTES {
            return Err(DescriptorError::Truncated);
        }
        if bytes[1] != CLASS_SPECIFIC_INTERFACE_DESCRIPTOR_TYPE || bytes[2] != NCM {
            return Err(DescriptorError::NotThatDescriptor);
        }
        let length_bytes = bytes[0];
        if usize::from(length_bytes) < NETWORK_CONTROL_MODEL_DESCRIPTOR_BYTES {
            return Err(DescriptorError::NotThatDescriptor);
        }
        if bytes.len() < usize::from(length_bytes) {
            return Err(DescriptorError::Truncated);
        }
        Ok(NetworkControlModelDescriptor {
            length_bytes,
            version_binary_coded_decimal: u16::from_le_bytes([bytes[3], bytes[4]]),
            capabilities: bytes[5],
        })
    }

    /// `bFunctionLength`: how many bytes the descriptor says it holds, at least
    /// [`NETWORK_CONTROL_MODEL_DESCRIPTOR_BYTES`].
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "bFunctionLength")]
    #[must_use]
    pub const fn length_bytes(&self) -> u8 {
        self.length_bytes
    }

    /// `bcdNcmVersion`: the release, binary coded decimal, `0x0100` for NCM 1.0.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "bcdNcmVersion")]
    #[must_use]
    pub const fn release_binary_coded_decimal(&self) -> u16 {
        self.version_binary_coded_decimal
    }

    /// `bmNetworkCapabilities`: one bit for each capability the function supports.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "bmNetworkCapabilities")]
    #[must_use]
    pub const fn capabilities(&self) -> u8 {
        self.capabilities
    }
}
