//! **The binary object store and its device capability descriptors**: what a USB 3 device says
//! about the speeds it supports, its link power management and its exit latencies.

use super::Speed;

/// `bDescriptorType` of a binary object store (BOS) descriptor (USB 3.2 section 9.6.2).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "BOS")]
pub const BINARY_OBJECT_STORE: u8 = 0x0f;
/// How many bytes a BOS descriptor's own header holds (USB 3.2 Table 9-12).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const BINARY_OBJECT_STORE_HEADER_BYTES: usize = 5;
/// `bDescriptorType` of a BOS device capability descriptor (USB 3.2 section 9.6.2).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const DEVICE_CAPABILITY: u8 = 0x10;
/// How many bytes a device capability descriptor holds before its capability-specific fields.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const DEVICE_CAPABILITY_DESCRIPTOR_BYTES: usize = 3;
/// `bDevCapabilityType` of a USB 2.0 extension capability, whose attributes say whether the
/// device supports Link Power Management (LPM), per the ECN.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "bDevCapabilityType")]
pub const USB_2_0_EXTENSION_CAPABILITY_TYPE: u8 = 2;
/// How many bytes a USB 2.0 extension capability holds.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const USB_2_0_EXTENSION_CAPABILITY_BYTES: usize = 7;
/// `bDevCapabilityType` of a `SuperSpeed` capability (USB 3.2 section 9.6.2.2), which Table 9-14
/// names `SUPERSPEED_USB`.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "SUPERSPEED_USB")]
#[doc(alias = "bDevCapabilityType")]
pub const SUPER_SPEED_CAPABILITY_TYPE: u8 = 3;
/// How many bytes a `SuperSpeed` capability holds.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const SUPER_SPEED_CAPABILITY_BYTES: usize = 10;

/// **Why a binary object store was refused.** It mirrors
/// [`DescriptorError`](super::DescriptorError), because a BOS has
/// its own length and a total length of its own. A later release may add a refusal, or a field to
/// one, so a `match` on it ends in a wildcard arm and a pattern on a variant's fields ends in `..`.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
#[doc(alias = "BosError")]
pub enum BinaryObjectStoreError {
    /// Fewer bytes than the BOS descriptor's fixed header needs.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Truncated,
    /// The bytes are not a BOS descriptor, or its `bLength` is shorter than the header.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    NotThatDescriptor,
    /// A capability descriptor inside the BOS has a length of zero or one, runs past
    /// `wTotalLength`, or is a device capability too short to hold its capability type. `offset_bytes`
    /// is the byte offset of the bad descriptor within the BOS.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    Malformed {
        /// Byte offset of the bad descriptor within the binary object store.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        offset_bytes: u16,
    },
    /// The buffer holds fewer bytes than the BOS's `wTotalLength`: the read was cut short, or the
    /// buffer it was read into is too small.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    Incomplete {
        /// How many bytes the buffer holds.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        received_length_bytes: u16,
        /// (`total_length_bytes`, `wTotalLength` in USB 3.2 Table 9-12): the BOS's length in bytes, as
        /// its header declares it.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        #[doc(alias = "wTotalLength")]
        total_length_bytes: u16,
    },
}

/// One line in lower case with no closing period, naming the field a variant carries.
impl core::fmt::Display for BinaryObjectStoreError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Truncated => f.write_str("descriptor shorter than its fixed header"),
            Self::NotThatDescriptor => f.write_str("not the descriptor that was asked for"),
            Self::Malformed { offset_bytes } => {
                write!(
                    f,
                    "malformed descriptor at byte offset {offset_bytes} of the binary object store"
                )
            }
            Self::Incomplete {
                received_length_bytes,
                total_length_bytes,
            } => write!(
                f,
                "binary object store of {received_length_bytes} bytes is shorter than its total \
                 length of {total_length_bytes} bytes"
            ),
        }
    }
}

/// A refusal wraps no other error, so `source` is `None`.
impl core::error::Error for BinaryObjectStoreError {}

/// **A binary object store (BOS) descriptor** (USB 3.2 section 9.6.2): the device capabilities a
/// USB 3 device reports, such as link power management and the speeds it supports. It is asked
/// for with `GET_DESCRIPTOR` of type [`BINARY_OBJECT_STORE`] at index 0, and its `wTotalLength`
/// covers the header and every capability descriptor beneath it. Only
/// [`BinaryObjectStoreDescriptor::parse`] builds one, and its fields are private, each read through
/// a method named for it.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
#[doc(alias = "BOS")]
pub struct BinaryObjectStoreDescriptor<'a> {
    /// (`total_length`, `wTotalLength` in USB 3.2 Table 9-12): the header plus every capability
    /// descriptor.
    #[doc(alias = "wTotalLength")]
    total_length: u16,
    /// `bNumDeviceCaps`: how many capability descriptors the device says the BOS holds. A walk
    /// reads the capabilities that do follow and does not trust this count.
    #[doc(alias = "bNumDeviceCaps")]
    device_capabilities: u8,
    /// The BOS's own bytes, exactly `total_length` of them.
    bytes: &'a [u8],
}

impl<'a> BinaryObjectStoreDescriptor<'a> {
    /// (`total_length_bytes`, `wTotalLength` in USB 3.2 Table 9-12): the header plus every capability
    /// descriptor.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "wTotalLength")]
    #[must_use]
    pub const fn total_length_bytes(&self) -> u16 {
        self.total_length
    }

    /// `bNumDeviceCaps`: how many capability descriptors the device says the BOS holds. A walk
    /// reads the capabilities that do follow and does not trust this count.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "bNumDeviceCaps")]
    #[must_use]
    pub const fn device_capabilities(&self) -> u8 {
        self.device_capabilities
    }

    /// The capability descriptors beneath the header, one at a time.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::BinaryObjectStoreError;
    /// use universal_serial_bus_host::descriptor::{BinaryObjectStoreDescriptor, DeviceCapability};
    ///
    /// fn main() -> Result<(), BinaryObjectStoreError> {
    ///     // A BOS with one USB 2.0 extension capability that supports link power management.
    ///     let bos = BinaryObjectStoreDescriptor::parse(&[
    ///         5, 0x0f, 12, 0, 1, 7, 0x10, 2, 2, 0, 0, 0,
    ///     ])?;
    ///     let capabilities = bos.capabilities().collect::<Result<Vec<_>, _>>()?;
    ///     let [DeviceCapability::Usb20Extension(extension)] = capabilities.as_slice() else {
    ///         panic!("one USB 2.0 extension");
    ///     };
    ///     assert!(extension.supports_link_power_management());
    ///     Ok(())
    /// }
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn capabilities(&self) -> DeviceCapabilities<'a> {
        DeviceCapabilities {
            bytes: self.bytes,
            at: usize::from(self.bytes[0]),
            total: usize::from(self.total_length),
            done: false,
        }
    }
}

impl BinaryObjectStoreDescriptor<'_> {
    /// Parse a BOS descriptor, its header and every capability beneath it. A buffer longer than
    /// `bLength` is accepted and its tail ignored, since the caller reads it into whatever buffer
    /// it has.
    ///
    /// # Errors
    ///
    /// [`BinaryObjectStoreError::Truncated`] when `bytes` holds fewer than
    /// [`BINARY_OBJECT_STORE_HEADER_BYTES`] bytes, [`BinaryObjectStoreError::NotThatDescriptor`]
    /// when `bDescriptorType` is not [`BINARY_OBJECT_STORE`] or `bLength` is shorter than the
    /// header, [`BinaryObjectStoreError::Malformed`] at offset 0 when `bLength` runs past
    /// `wTotalLength`, and [`BinaryObjectStoreError::Incomplete`] when `bytes` holds fewer than
    /// `wTotalLength`.
    /// A capability descriptor beneath the header that is malformed is not refused here; the walk
    /// yields it as [`BinaryObjectStoreError::Malformed`] when it reaches it.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::descriptor::BinaryObjectStoreDescriptor;
    /// use universal_serial_bus_host::BinaryObjectStoreError;
    ///
    /// let bos = BinaryObjectStoreDescriptor::parse(&[5, 0x0f, 5, 0, 0]).unwrap();
    /// assert_eq!((bos.total_length_bytes(), bos.device_capabilities()), (5, 0));
    /// assert_eq!(
    ///     BinaryObjectStoreDescriptor::parse(&[5, 0x0f]),
    ///     Err(BinaryObjectStoreError::Truncated)
    /// );
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn parse(bytes: &[u8]) -> Result<BinaryObjectStoreDescriptor<'_>, BinaryObjectStoreError> {
        if bytes.len() < BINARY_OBJECT_STORE_HEADER_BYTES {
            return Err(BinaryObjectStoreError::Truncated);
        }
        if (bytes[0] as usize) < BINARY_OBJECT_STORE_HEADER_BYTES || bytes[1] != BINARY_OBJECT_STORE
        {
            return Err(BinaryObjectStoreError::NotThatDescriptor);
        }
        let total_length = u16::from_le_bytes([bytes[2], bytes[3]]);
        if usize::from(total_length) < usize::from(bytes[0]) {
            return Err(BinaryObjectStoreError::Malformed { offset_bytes: 0 });
        }
        if bytes.len() < usize::from(total_length) {
            return Err(BinaryObjectStoreError::Incomplete {
                received_length_bytes: u16::try_from(bytes.len()).unwrap_or(u16::MAX),
                total_length_bytes: total_length,
            });
        }
        Ok(BinaryObjectStoreDescriptor {
            total_length,
            device_capabilities: bytes[4],
            bytes: &bytes[..usize::from(total_length)],
        })
    }
}

/// **The capability descriptors beneath a BOS header, one at a time**: each descriptor's bytes,
/// length and type included, in the order the device sent them. It covers exactly the BOS's
/// `wTotalLength`, and refuses a descriptor of length zero or one, one that runs past the total,
/// or a device capability too short to hold its capability type, as
/// [`BinaryObjectStoreError::Malformed`] with its offset, ending the walk there. A walk ends quietly only when the last descriptor ends
/// exactly at `wTotalLength`.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone)]
pub struct DeviceCapabilities<'a> {
    bytes: &'a [u8],
    /// The offset of the next descriptor.
    at: usize,
    total: usize,
    /// Set once the walk has ended, after a refusal or at the end of the bytes.
    done: bool,
}

impl<'a> DeviceCapabilities<'a> {
    /// End the walk with a refusal naming the descriptor at `at`.
    fn malformed(
        &mut self,
        at: usize,
    ) -> Option<Result<DeviceCapability<'a>, BinaryObjectStoreError>> {
        self.done = true;
        Some(Err(BinaryObjectStoreError::Malformed {
            offset_bytes: u16::try_from(at).unwrap_or(u16::MAX),
        }))
    }
}

impl<'a> Iterator for DeviceCapabilities<'a> {
    type Item = Result<DeviceCapability<'a>, BinaryObjectStoreError>;

    fn next(&mut self) -> Option<Result<DeviceCapability<'a>, BinaryObjectStoreError>> {
        let bytes = self.bytes;
        let at = self.at;
        let total = self.total;
        if self.done || at == total {
            self.done = true;
            return None;
        }
        // `parse` refused a header whose `bLength` runs past the total, so `at` is inside it.
        let len = usize::from(bytes[at]);
        if len < 2 || at + len > total {
            return self.malformed(at);
        }
        if bytes[at + 1] != DEVICE_CAPABILITY {
            self.at = at + len;
            return Some(Ok(DeviceCapability::Other(&bytes[at..at + len])));
        }
        if len < DEVICE_CAPABILITY_DESCRIPTOR_BYTES {
            return self.malformed(at);
        }
        self.at = at + len;
        let descriptor = &bytes[at..at + len];
        Some(Ok(match descriptor[2] {
            USB_2_0_EXTENSION_CAPABILITY_TYPE if len >= USB_2_0_EXTENSION_CAPABILITY_BYTES => {
                DeviceCapability::Usb20Extension(Usb20ExtensionCapability::from_layout(descriptor))
            }
            SUPER_SPEED_CAPABILITY_TYPE if len >= SUPER_SPEED_CAPABILITY_BYTES => {
                DeviceCapability::SuperSpeed(SuperSpeedCapability::from_layout(descriptor))
            }
            _ => DeviceCapability::Other(descriptor),
        }))
    }
}

impl core::iter::FusedIterator for DeviceCapabilities<'_> {}

/// **One device capability descriptor of a BOS**, read by its `bDevCapabilityType` as
/// [`DeviceCapabilities`] yields it. A later release may read another type, so a `match` on it
/// ends in a wildcard arm.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum DeviceCapability<'a> {
    /// A USB 2.0 extension capability, which says whether the device supports link power
    /// management (USB 2.0 LPM ECN).
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Usb20Extension(Usb20ExtensionCapability),
    /// A `SuperSpeed` capability (USB 3.2 section 9.6.2.2).
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    SuperSpeed(SuperSpeedCapability),
    /// Any other capability, its bytes whole, length and type included: one this release does not
    /// read, a device capability too short for its own layout, or a descriptor that is not a
    /// device capability at all.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Other(&'a [u8]),
}

/// **A USB 2.0 extension capability** (USB 2.0 LPM ECN): its one field is `bmAttributes`, whose
/// bit 1 says the device supports link power management. It is [`DeviceCapability::Usb20Extension`]
/// when a BOS holds one. The best effective service latency (BESL) fields in bits 2 to 15 are not
/// decoded; [`Usb20ExtensionCapability::attributes`] holds them as the device sent them.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct Usb20ExtensionCapability {
    /// `bmAttributes`: bit 1 set for a device that supports link power management, and bits 2 to
    /// 15 for its best effective service latency; bit 0 is reserved.
    #[doc(alias = "bmAttributes")]
    attributes: u32,
}

impl Usb20ExtensionCapability {
    /// `bmAttributes`: bit 1 set for a device that supports link power management, and bits 2 to
    /// 15 for its best effective service latency; bit 0 is reserved.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "bmAttributes")]
    #[must_use]
    pub const fn attributes(&self) -> u32 {
        self.attributes
    }

    /// Whether the device supports link power management (LPM), bit 1 of `bmAttributes`. Bit 0
    /// is reserved and is not read.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "LPM")]
    #[must_use]
    pub const fn supports_link_power_management(&self) -> bool {
        self.attributes & 0b10 != 0
    }

    /// Read the fields of bytes already checked to hold the layout.
    fn from_layout(bytes: &[u8]) -> Usb20ExtensionCapability {
        Usb20ExtensionCapability {
            attributes: u32::from_le_bytes([bytes[3], bytes[4], bytes[5], bytes[6]]),
        }
    }
}

/// **A `SuperSpeed` capability** (USB 3.2 section 9.6.2.2): the speeds the device supports, the
/// lowest speed at which all of its functions are available, whether it sends latency tolerance
/// messages, and its exit latencies from the U1 and U2 link states. A `SuperSpeed` device always
/// supports the U1 and U2 link states, so this capability has no link power management bit.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct SuperSpeedCapability {
    /// `bmAttributes`: bit 1 set for a device that supports latency tolerance messaging; bit 0
    /// and bits 2 to 7 are reserved.
    #[doc(alias = "bmAttributes")]
    attributes: u8,
    /// `wSpeedsSupported`: a bit for each speed the device supports. Bit 0 is low speed, bit 1
    /// full speed, bit 2 high speed and bit 3 `SuperSpeed` (Gen 1); bits 4 to 15 are reserved. A
    /// `SuperSpeedPlus` device reports its rates in a capability of its own, type 0x0a.
    #[doc(alias = "wSpeedsSupported")]
    speeds_supported: u16,
    /// `bFunctionalitySupport`: the bit number in `wSpeedsSupported` of the lowest speed at which
    /// all of the device's functions are available. 0 is low speed, 1 full, 2 high and 3
    /// `SuperSpeed`; any other value names no speed.
    #[doc(alias = "bFunctionalitySupport")]
    lowest_fully_functional_speed_code: u8,
    /// `bU1DevExitLat`: the device's exit latency from the U1 link state, in microseconds.
    #[doc(alias = "bU1DevExitLat")]
    u1_exit_latency_microseconds: u8,
    /// (`u2_exit_latency_microseconds`, `wU2DevExitLat` in USB 3.2 Table 9-14): the device's exit
    /// latency from the U2 link state, in microseconds.
    #[doc(alias = "wU2DevExitLat")]
    u2_exit_latency_microseconds: u16,
}

impl SuperSpeedCapability {
    /// `bmAttributes`: bit 1 set for a device that supports latency tolerance messaging; bit 0
    /// and bits 2 to 7 are reserved.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "bmAttributes")]
    #[must_use]
    pub const fn attributes(&self) -> u8 {
        self.attributes
    }

    /// Whether the device supports latency tolerance messaging (`LTM Capable`, bit 1 of
    /// `bmAttributes`).
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "LTM")]
    #[must_use]
    pub const fn supports_latency_tolerance_messaging(&self) -> bool {
        self.attributes & 2 != 0
    }

    /// `wSpeedsSupported`: a bit for each speed the device supports. Bit 0 is low speed, bit 1
    /// full speed, bit 2 high speed and bit 3 `SuperSpeed` (Gen 1); bits 4 to 15 are reserved. A
    /// `SuperSpeedPlus` device reports its rates in a capability of its own, type 0x0a.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "wSpeedsSupported")]
    #[must_use]
    pub const fn speeds_supported(&self) -> u16 {
        self.speeds_supported
    }

    /// Whether the device supports `speed`, from its own bit of `wSpeedsSupported`:
    /// [`Speed::Super`] reads bit 3, and no speed reads a reserved bit.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn supports_speed(&self, speed: Speed) -> bool {
        let bits = match speed {
            Speed::Low => 0x0001,
            Speed::Full => 0x0002,
            Speed::High => 0x0004,
            Speed::Super => 0x0008,
        };
        self.speeds_supported & bits != 0
    }

    /// `bFunctionalitySupport`: the lowest speed at which all of the device's functions are
    /// available, when its value is the bit number of a speed in `wSpeedsSupported` (0 low, 1
    /// full, 2 high, 3 `SuperSpeed`). A device may still work, with fewer functions, at a lower
    /// speed it supports.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "bFunctionalitySupport")]
    #[must_use]
    pub const fn lowest_fully_functional_speed(&self) -> Option<Speed> {
        match self.lowest_fully_functional_speed_code {
            0 => Some(Speed::Low),
            1 => Some(Speed::Full),
            2 => Some(Speed::High),
            3 => Some(Speed::Super),
            _ => None,
        }
    }

    /// `bU1DevExitLat`: the device's exit latency from the U1 link state, in microseconds.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "bU1DevExitLat")]
    #[must_use]
    pub const fn u1_exit_latency_microseconds(&self) -> u8 {
        self.u1_exit_latency_microseconds
    }

    /// (`u2_exit_latency_microseconds`, `wU2DevExitLat` in USB 3.2 Table 9-14): the device's exit
    /// latency from the U2 link state, in microseconds.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "wU2DevExitLat")]
    #[must_use]
    pub const fn u2_exit_latency_microseconds(&self) -> u16 {
        self.u2_exit_latency_microseconds
    }

    /// Read the fields of bytes already checked to hold the layout.
    fn from_layout(bytes: &[u8]) -> SuperSpeedCapability {
        SuperSpeedCapability {
            attributes: bytes[3],
            speeds_supported: u16::from_le_bytes([bytes[4], bytes[5]]),
            lowest_fully_functional_speed_code: bytes[6],
            u1_exit_latency_microseconds: bytes[7],
            u2_exit_latency_microseconds: u16::from_le_bytes([bytes[8], bytes[9]]),
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use std::string::ToString;
    use std::vec::Vec;

    use super::*;

    /// The BOS parser reads its length and count, its capability walk reads both typed
    /// capabilities from their bytes, and a malformed or short capability is refused.
    #[test]
    fn a_bos_reads_its_capabilities() {
        let bytes = [
            5, 0x0f, 22, 0, 2, // BOS, 22 bytes, two capabilities
            7, 0x10, 2, 2, 0, 0, 0, // USB 2.0 extension: LPM in bit 1
            10, 0x10, 3, 2, 0x0e, 0, 2, 10, 32,
            0, // SuperSpeed capability: LTM, high speed up
        ];
        let bos = BinaryObjectStoreDescriptor::parse(&bytes).unwrap();
        assert_eq!(
            (bos.total_length_bytes(), bos.device_capabilities()),
            (22, 2)
        );
        let capabilities: Vec<_> = bos.capabilities().collect::<Result<_, _>>().unwrap();
        let DeviceCapability::Usb20Extension(extension) = capabilities[0] else {
            panic!("a USB 2.0 extension");
        };
        assert_eq!(extension.attributes(), 2);
        assert!(extension.supports_link_power_management());
        // Bit 0 is reserved: a device that sets only it does not support link power management.
        let reserved = [5, 0x0f, 12, 0, 1, 7, 0x10, 2, 1, 0, 0, 0];
        let bos = BinaryObjectStoreDescriptor::parse(&reserved).unwrap();
        let Some(Ok(DeviceCapability::Usb20Extension(extension))) = bos.capabilities().next()
        else {
            panic!("a USB 2.0 extension");
        };
        assert!(!extension.supports_link_power_management());
        let DeviceCapability::SuperSpeed(superspeed) = capabilities[1] else {
            panic!("a SuperSpeed capability");
        };
        assert_eq!(superspeed.attributes(), 2);
        assert!(superspeed.supports_latency_tolerance_messaging());
        assert_eq!(superspeed.speeds_supported(), 0x0e);
        assert_eq!(
            superspeed.lowest_fully_functional_speed(),
            Some(Speed::High)
        );
        assert!(superspeed.supports_speed(Speed::High));
        assert!(!superspeed.supports_speed(Speed::Low));
        assert_eq!(
            (
                superspeed.u1_exit_latency_microseconds(),
                superspeed.u2_exit_latency_microseconds(),
            ),
            (10, 32)
        );
    }

    /// A truncated or incomplete BOS and a malformed, unread or short capability are refused or
    /// yielded whole, and the walk ends where the last capability does.
    #[test]
    fn a_bos_refuses_what_it_cannot_read() {
        assert_eq!(
            BinaryObjectStoreDescriptor::parse(&[5, 0x0f]),
            Err(BinaryObjectStoreError::Truncated)
        );
        assert_eq!(
            BinaryObjectStoreDescriptor::parse(&[5, 0x10, 5, 0, 0]),
            Err(BinaryObjectStoreError::NotThatDescriptor)
        );
        assert_eq!(
            BinaryObjectStoreDescriptor::parse(&[5, 0x0f, 4, 0, 0]),
            Err(BinaryObjectStoreError::Malformed { offset_bytes: 0 })
        );
        assert_eq!(
            BinaryObjectStoreDescriptor::parse(&[5, 0x0f, 22, 0, 2]),
            Err(BinaryObjectStoreError::Incomplete {
                received_length_bytes: 5,
                total_length_bytes: 22,
            })
        );
        // A capability of length 1 ends the walk with its offset, and one that is not a device
        // capability is yielded whole.
        let malformed = [5, 0x0f, 7, 0, 1, 1, 0x10];
        let bos = BinaryObjectStoreDescriptor::parse(&malformed).unwrap();
        assert_eq!(
            bos.capabilities().next(),
            Some(Err(BinaryObjectStoreError::Malformed { offset_bytes: 5 }))
        );
        let other = [5, 0x0f, 7, 0, 1, 2, 0xff];
        let bos = BinaryObjectStoreDescriptor::parse(&other).unwrap();
        let mut capabilities = bos.capabilities();
        match capabilities.next() {
            Some(Ok(DeviceCapability::Other(bytes))) => assert_eq!(bytes, [2, 0xff]),
            _ => panic!("a descriptor of another type is yielded whole"),
        }
        // The next capability starts after the whole of the one before it.
        assert_eq!(capabilities.next(), None);
        // A capability that runs past the total, and a device capability too short for its type.
        let overrun = [5, 0x0f, 8, 0, 1, 6, 0x10, 2];
        let bos = BinaryObjectStoreDescriptor::parse(&overrun).unwrap();
        assert_eq!(
            bos.capabilities().next(),
            Some(Err(BinaryObjectStoreError::Malformed { offset_bytes: 5 }))
        );
        let short = [5, 0x0f, 7, 0, 1, 2, 0x10];
        let bos = BinaryObjectStoreDescriptor::parse(&short).unwrap();
        assert_eq!(
            bos.capabilities().next(),
            Some(Err(BinaryObjectStoreError::Malformed { offset_bytes: 5 }))
        );
        // A device capability this release does not read is yielded whole, at its minimum
        // three-byte length too.
        for unknown in [
            &[5, 0x0f, 9, 0, 1, 4, 0x10, 9, 0][..],
            &[5, 0x0f, 8, 0, 1, 3, 0x10, 9][..],
        ] {
            let bos = BinaryObjectStoreDescriptor::parse(unknown).unwrap();
            match bos.capabilities().next() {
                Some(Ok(DeviceCapability::Other(bytes))) => assert_eq!(bytes[1], 0x10),
                _ => panic!("an unread capability is yielded whole"),
            }
        }
        // A typed capability shorter than its layout is yielded whole rather than read.
        for subtype in [2, 3] {
            let short = [5, 0x0f, 9, 0, 1, 4, 0x10, subtype, 0];
            let bos = BinaryObjectStoreDescriptor::parse(&short).unwrap();
            match bos.capabilities().next() {
                Some(Ok(DeviceCapability::Other(bytes))) => assert_eq!(bytes[2], subtype),
                _ => panic!("a short typed capability is yielded whole"),
            }
        }
        // A BOS header whose length is shorter than the header is refused.
        assert_eq!(
            BinaryObjectStoreDescriptor::parse(&[4, 0x0f, 5, 0, 0]),
            Err(BinaryObjectStoreError::NotThatDescriptor)
        );
    }

    /// A `SuperSpeed` capability reads each speed, the lowest fully functional speed and latency
    /// tolerance messaging from its own bits, and no reserved bit.
    #[test]
    fn a_super_speed_capability_reads_its_own_bits() {
        // A SuperSpeed capability whose attributes and least speed are zero.
        let zero = [5, 0x0f, 15, 0, 1, 10, 0x10, 3, 0, 0, 0, 0, 0, 0, 0];
        let bos = BinaryObjectStoreDescriptor::parse(&zero).unwrap();
        let Some(Ok(DeviceCapability::SuperSpeed(superspeed))) = bos.capabilities().next() else {
            panic!("a SuperSpeed capability");
        };
        assert_eq!(superspeed.attributes(), 0);
        assert!(!superspeed.supports_latency_tolerance_messaging());
        assert!(!superspeed.supports_speed(Speed::Super));
        // `bFunctionalitySupport` is the bit number of a speed in `wSpeedsSupported`, and each
        // speed reads its own bit only.
        for (code, speed) in [
            (0, Some(Speed::Low)),
            (1, Some(Speed::Full)),
            (2, Some(Speed::High)),
            (3, Some(Speed::Super)),
            (4, None),
            (0xff, None),
        ] {
            let mut capability = zero;
            capability[11] = code;
            capability[9] = 1u8.checked_shl(u32::from(code)).unwrap_or(0);
            let bos = BinaryObjectStoreDescriptor::parse(&capability).unwrap();
            let Some(Ok(DeviceCapability::SuperSpeed(superspeed))) = bos.capabilities().next()
            else {
                panic!("a SuperSpeed capability");
            };
            assert_eq!(superspeed.lowest_fully_functional_speed(), speed);
            for other in [Speed::Low, Speed::Full, Speed::High, Speed::Super] {
                assert_eq!(superspeed.supports_speed(other), Some(other) == speed);
            }
        }
        // Bit 0 of `bmAttributes` is reserved and is not latency tolerance.
        let mut reserved = zero;
        reserved[8] = 1;
        let bos = BinaryObjectStoreDescriptor::parse(&reserved).unwrap();
        let Some(Ok(DeviceCapability::SuperSpeed(superspeed))) = bos.capabilities().next() else {
            panic!("a SuperSpeed capability");
        };
        assert!(!superspeed.supports_latency_tolerance_messaging());
    }

    /// Each `BinaryObjectStoreError` prints one lower-case line, and is a `core::error::Error`.
    #[test]
    fn each_bos_refusal_prints_its_line_and_is_an_error() {
        for (error, message) in [
            (
                BinaryObjectStoreError::Truncated,
                "descriptor shorter than its fixed header",
            ),
            (
                BinaryObjectStoreError::NotThatDescriptor,
                "not the descriptor that was asked for",
            ),
            (
                BinaryObjectStoreError::Malformed { offset_bytes: 9 },
                "malformed descriptor at byte offset 9 of the binary object store",
            ),
            (
                BinaryObjectStoreError::Incomplete {
                    received_length_bytes: 5,
                    total_length_bytes: 22,
                },
                "binary object store of 5 bytes is shorter than its total length of 22 bytes",
            ),
        ] {
            assert_eq!(error.to_string(), message);
            let error: &dyn core::error::Error = &error;
            assert!(error.source().is_none());
        }
    }
}
