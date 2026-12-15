//! The hub descriptor and the status change bitmap it sizes.

use super::*;

/// **How a hub switches its ports' power**: `wHubCharacteristics` bits 1:0 (USB 2.0 Table 11-13).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerSwitching {
    /// 00: all ports are powered at once.
    Ganged,
    /// 01: each port is powered on its own.
    Individual,
    /// 1X: no power switching, which only a USB 1.0 hub reports. The ports are powered whenever
    /// the hub is.
    None,
}

/// **How a hub reports an over-current condition**: `wHubCharacteristics` bits 4:3 (USB 2.0
/// Table 11-13).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverCurrentProtection {
    /// 00: for all ports together, in the hub's own status.
    Global,
    /// 01: for each port, in that port's status.
    Individual,
    /// 1X: no over-current protection.
    None,
}

/// The longest status change bitmap, in bytes: one bit for the hub and one for each of 255 ports.
const BITMAP_MAXIMUM_BYTES: usize = 32;

/// **The hub descriptor** (USB 2.0 section 11.23.2.1, Table 11-13): how many ports the hub has, how
/// it powers them and guards them, and which hold a device that cannot be unplugged. Only
/// [`HubDescriptor::parse`] builds one, and
/// its fields are private, each read through a method of the same name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct HubDescriptor {
    /// `bNbrPorts`: how many downstream ports the hub has, at least 1. Ports are numbered from 1.
    #[doc(alias = "bNbrPorts")]
    ports: u8,
    /// `wHubCharacteristics` as the hub sent it. [`HubDescriptor::power_switching`],
    /// [`HubDescriptor::is_compound_device`], [`HubDescriptor::over_current_protection`],
    /// [`HubDescriptor::transaction_translator_think_time_bit_times`] and
    /// [`HubDescriptor::has_port_indicators`] read its fields.
    #[doc(alias = "wHubCharacteristics")]
    characteristics: u16,
    /// (`power_on_to_power_good_code`, `bPwrOn2PwrGood` in USB 2.0 Table 11-13): how long a port
    /// takes from the start of power-on until its power is good, in units of 2 milliseconds, so a
    /// code carrying no unit. [`HubDescriptor::power_on_to_power_good_milliseconds`] converts it.
    #[doc(alias = "bPwrOn2PwrGood")]
    power_on_to_power_good_code: u8,
    /// `bHubContrCurrent`: the most current the hub's controller draws, in milliamperes.
    #[doc(alias = "bHubContrCurrent")]
    controller_current_milliamperes: u8,
    /// `DeviceRemovable` as the hub sent it, one bit for each port, bit 0 reserved, then zero.
    /// [`HubDescriptor::is_device_removable`] reads no bit past the port count.
    removable: [u8; BITMAP_MAXIMUM_BYTES],
}

impl HubDescriptor {
    /// `bNbrPorts`: how many downstream ports the hub has, at least 1. Ports are numbered from 1.
    #[doc(alias = "bNbrPorts")]
    #[must_use]
    pub const fn ports(&self) -> u8 {
        self.ports
    }

    /// `wHubCharacteristics` as the hub sent it. [`HubDescriptor::power_switching`],
    /// [`HubDescriptor::is_compound_device`], [`HubDescriptor::over_current_protection`],
    /// [`HubDescriptor::transaction_translator_think_time_bit_times`] and
    /// [`HubDescriptor::has_port_indicators`] read its fields.
    #[doc(alias = "wHubCharacteristics")]
    #[must_use]
    pub const fn characteristics(&self) -> u16 {
        self.characteristics
    }

    /// (`power_on_to_power_good_code`, `bPwrOn2PwrGood` in USB 2.0 Table 11-13): how long a port
    /// takes from the start of power-on until its power is good, in units of 2 milliseconds, so a
    /// code carrying no unit. [`HubDescriptor::power_on_to_power_good_milliseconds`] converts it.
    #[doc(alias = "bPwrOn2PwrGood")]
    #[must_use]
    pub const fn power_on_to_power_good_code(&self) -> u8 {
        self.power_on_to_power_good_code
    }

    /// `bHubContrCurrent`: the most current the hub's controller draws, in milliamperes.
    #[doc(alias = "bHubContrCurrent")]
    #[must_use]
    pub const fn controller_current_milliamperes(&self) -> u8 {
        self.controller_current_milliamperes
    }
}

/// How many bytes a bitmap with one bit for the hub and one for each of `ports` ports holds (USB
/// 2.0 section 11.12.4 and Table 11-13): bit 0 is the hub's, bit `n` is port `n`'s, and the bitmap
/// is padded to a whole byte.
const fn bitmap_size_bytes(ports: u8) -> usize {
    ports as usize / 8 + 1
}

impl HubDescriptor {
    /// Parse a hub descriptor: the seven-byte header and the `DeviceRemovable` bitmap after it. The
    /// `PortPwrCtrlMask` that follows is not read: USB 2.0 Table 11-13 keeps it only for USB 1.0
    /// software and says every bit is set, and QEMU's `usb-hub` sends it one byte short for eight
    /// ports. A buffer longer than the descriptor is accepted and its tail ignored.
    ///
    /// # Errors
    ///
    /// [`HubError::Descriptor`] holding [`DescriptorError::Truncated`] when `bytes` holds fewer
    /// bytes than the header and the `DeviceRemovable` bitmap for its declared ports, or
    /// [`DescriptorError::NotThatDescriptor`] when `bDescriptorType` is not
    /// [`HUB_DESCRIPTOR_TYPE`] or `bDescLength` is shorter than that layout.
    /// [`HubError::NoPorts`] for a hub that declares zero ports.
    ///
    /// # Examples
    ///
    /// The hub descriptor of QEMU's `usb-hub`, as it sent it: eight ports, no power switching,
    /// over-current reported for each port.
    ///
    /// ```
    /// use universal_serial_bus_host::hub::{HubDescriptor, HubError, PowerSwitching};
    ///
    /// # fn main() -> Result<(), HubError> {
    /// let hub = HubDescriptor::parse(&[10, 0x29, 8, 0x0a, 0, 1, 0, 0, 0, 0xff])?;
    /// assert_eq!(hub.ports(), 8);
    /// assert_eq!(hub.power_switching(), PowerSwitching::None);
    /// assert_eq!(hub.power_on_to_power_good_milliseconds(), 2);
    /// # Ok(())
    /// # }
    /// ```
    pub fn parse(bytes: &[u8]) -> Result<HubDescriptor, HubError> {
        if bytes.len() < HUB_DESCRIPTOR_HEADER_BYTES {
            return Err(DescriptorError::Truncated.into());
        }
        if bytes[1] != HUB_DESCRIPTOR_TYPE {
            return Err(DescriptorError::NotThatDescriptor.into());
        }
        let ports = bytes[2];
        if ports == 0 {
            return Err(HubError::NoPorts);
        }
        let end = HUB_DESCRIPTOR_HEADER_BYTES + bitmap_size_bytes(ports);
        if usize::from(bytes[0]) < end {
            return Err(DescriptorError::NotThatDescriptor.into());
        }
        if bytes.len() < end {
            return Err(DescriptorError::Truncated.into());
        }
        let mut removable = [0u8; BITMAP_MAXIMUM_BYTES];
        removable[..end - HUB_DESCRIPTOR_HEADER_BYTES]
            .copy_from_slice(&bytes[HUB_DESCRIPTOR_HEADER_BYTES..end]);
        Ok(HubDescriptor {
            ports,
            characteristics: u16::from_le_bytes([bytes[3], bytes[4]]),
            power_on_to_power_good_code: bytes[5],
            controller_current_milliamperes: bytes[6],
            removable,
        })
    }

    /// How the hub switches its ports' power (`wHubCharacteristics` bits 1:0).
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::hub::{HubDescriptor, PowerSwitching};
    ///
    /// let hub = HubDescriptor::parse(&[9, 0x29, 4, 0x01, 0, 50, 100, 0, 0xff]).unwrap();
    /// assert_eq!(hub.power_switching(), PowerSwitching::Individual);
    /// ```
    pub const fn power_switching(&self) -> PowerSwitching {
        match self.characteristics & 0x3 {
            0 => PowerSwitching::Ganged,
            1 => PowerSwitching::Individual,
            _ => PowerSwitching::None,
        }
    }

    /// Whether the hub is part of a compound device, one whose other functions sit behind
    /// ports that cannot be unplugged (`wHubCharacteristics` bit 2).
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::hub::HubDescriptor;
    ///
    /// let hub = HubDescriptor::parse(&[9, 0x29, 4, 0x04, 0, 50, 100, 0x02, 0xff]).unwrap();
    /// assert!(hub.is_compound_device());
    /// ```
    pub const fn is_compound_device(&self) -> bool {
        self.characteristics & 0x4 != 0
    }

    /// How the hub reports an over-current condition (`wHubCharacteristics` bits 4:3).
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::hub::{HubDescriptor, OverCurrentProtection};
    ///
    /// let hub = HubDescriptor::parse(&[9, 0x29, 4, 0x08, 0, 50, 100, 0, 0xff]).unwrap();
    /// assert_eq!(hub.over_current_protection(), OverCurrentProtection::Individual);
    /// ```
    pub const fn over_current_protection(&self) -> OverCurrentProtection {
        match (self.characteristics >> 3) & 0x3 {
            0 => OverCurrentProtection::Global,
            1 => OverCurrentProtection::Individual,
            _ => OverCurrentProtection::None,
        }
    }

    /// The most time the hub's transaction translator needs between two transactions, in
    /// full-speed bit times: 8, 16, 24 or 32 (`wHubCharacteristics` bits 6:5, the transaction
    /// translator (TT) think time).
    /// Only a high-speed hub has a translator; a full-speed hub sends zero, which reads as 8.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::hub::HubDescriptor;
    ///
    /// let hub = HubDescriptor::parse(&[9, 0x29, 4, 0x40, 0, 50, 100, 0, 0xff]).unwrap();
    /// assert_eq!(hub.transaction_translator_think_time_bit_times(), 24);
    /// ```
    #[doc(alias = "TT Think Time")]
    pub const fn transaction_translator_think_time_bit_times(&self) -> u8 {
        (((self.characteristics >> 5) & 0x3) as u8 + 1) * 8
    }

    /// Whether the ports carry indicator lights the host may set (`wHubCharacteristics` bit 7).
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::hub::HubDescriptor;
    ///
    /// let hub = HubDescriptor::parse(&[9, 0x29, 4, 0x80, 0, 50, 100, 0, 0xff]).unwrap();
    /// assert!(hub.has_port_indicators());
    /// ```
    pub const fn has_port_indicators(&self) -> bool {
        self.characteristics & 0x80 != 0
    }

    /// How long a port takes from the start of power-on until its power is good, in milliseconds:
    /// twice `bPwrOn2PwrGood`. A host waits this long after powering a port before it reads the
    /// port's status.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::hub::HubDescriptor;
    ///
    /// let hub = HubDescriptor::parse(&[9, 0x29, 4, 0, 0, 50, 100, 0, 0xff]).unwrap();
    /// assert_eq!(hub.power_on_to_power_good_milliseconds(), 100);
    /// ```
    pub const fn power_on_to_power_good_milliseconds(&self) -> u16 {
        self.power_on_to_power_good_code as u16 * 2
    }

    /// Whether the device on `port` can be unplugged (`DeviceRemovable`, where a set bit says it
    /// cannot). `None` for a port past [`HubDescriptor::ports`].
    ///
    /// # Errors
    ///
    /// `None` when `port` is above [`HubDescriptor::ports`].
    ///
    /// # Examples
    ///
    /// ```
    /// use core::num::NonZeroU8;
    /// use universal_serial_bus_host::hub::HubDescriptor;
    ///
    /// // Four ports; port 2 holds a device that cannot be unplugged (bit 2).
    /// let hub = HubDescriptor::parse(&[9, 0x29, 4, 0, 0, 50, 100, 0x04, 0xff]).unwrap();
    /// let port = |n| NonZeroU8::new(n).unwrap();
    /// assert_eq!(hub.is_device_removable(port(1)), Some(true));
    /// assert_eq!(hub.is_device_removable(port(2)), Some(false));
    /// assert_eq!(hub.is_device_removable(port(5)), None);
    /// ```
    pub const fn is_device_removable(&self, port: NonZeroU8) -> Option<bool> {
        let port = port.get();
        if port > self.ports {
            return None;
        }
        Some(self.removable[port as usize / 8] & (1 << (port % 8)) == 0)
    }

    /// How many bytes the hub's status change bitmap holds: one bit for the hub and one for each
    /// port, padded to a whole byte (USB 2.0 section 11.12.4). The status change endpoint's packet
    /// must hold at least this many.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::hub::HubDescriptor;
    ///
    /// let hub = HubDescriptor::parse(&[10, 0x29, 8, 0x0a, 0, 1, 0, 0, 0, 0xff]).unwrap();
    /// assert_eq!(hub.status_change_bitmap_size_bytes(), 2); // bits 0 to 8
    /// ```
    pub const fn status_change_bitmap_size_bytes(&self) -> usize {
        bitmap_size_bytes(self.ports)
    }

    /// **Read the status change endpoint's bitmap** (USB 2.0 section 11.12.4, Figure 11-22): bit 0
    /// says the hub's own status changed, and bit `n` that port `n`'s did. The iterator yields
    /// each change in bit order, the hub first. A buffer longer than
    /// [`HubDescriptor::status_change_bitmap_size_bytes`] is accepted and its tail ignored.
    ///
    /// # Errors
    ///
    /// [`StatusChangeBitmapError::Truncated`] when `bitmap` holds fewer than
    /// [`HubDescriptor::status_change_bitmap_size_bytes`] bytes, and
    /// [`StatusChangeBitmapError::PortPastCount`] when a bit past the last port is set.
    ///
    /// # Examples
    ///
    /// QEMU's eight-port `usb-hub` reporting a change on port 3:
    ///
    /// ```
    /// use core::num::NonZeroU8;
    /// use universal_serial_bus_host::hub::{HubDescriptor, StatusChange};
    ///
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let hub = HubDescriptor::parse(&[10, 0x29, 8, 0x0a, 0, 1, 0, 0, 0, 0xff])?;
    /// let mut changes = hub.status_changes(&[0x08, 0x00])?;
    /// assert_eq!(changes.next(), NonZeroU8::new(3).map(StatusChange::Port));
    /// assert_eq!(changes.next(), None);
    /// # Ok(())
    /// # }
    /// ```
    pub fn status_changes<'a>(
        &self,
        bitmap: &'a [u8],
    ) -> Result<StatusChanges<'a>, StatusChangeBitmapError> {
        status_changes(self.ports, bitmap)
    }
}

/// Read the status change bitmap of a hub with `ports` ports, refusing a bit past the last port.
fn status_changes<'a>(
    ports: u8,
    bitmap: &'a [u8],
) -> Result<StatusChanges<'a>, StatusChangeBitmapError> {
    let bytes = bitmap_size_bytes(ports);
    let Some(bitmap) = bitmap.get(..bytes) else {
        return Err(StatusChangeBitmapError::Truncated {
            received_length_bytes: bitmap.len(),
            bitmap_size_bytes: bytes,
        });
    };
    let last = bitmap[bytes - 1];
    let past = last & !((2u16 << (ports % 8)) - 1) as u8;
    if past != 0 {
        return Err(StatusChangeBitmapError::PortPastCount {
            port: ((bytes - 1) * 8) as u8 + past.trailing_zeros() as u8,
            ports,
        });
    }
    Ok(StatusChanges {
        rest: &bitmap[1..],
        byte: 0,
        pending: bitmap[0],
    })
}

/// **The USB 3 hub descriptor** (USB 3.2 section 10.15.2.1, Table 10-5): how many ports the hub
/// has, how it powers and guards them, and which hold a device that cannot be unplugged. It holds
/// the USB 2.0 header, then `bHubHdrDecLat`, `wHubDelay` and a two-byte `DeviceRemovable` bitmap.
/// Only [`SuperSpeedHubDescriptor::parse`] builds one, and its fields are private, each read
/// through a method of the same name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct SuperSpeedHubDescriptor {
    /// `bNbrPorts`: how many downstream ports the hub has, at least 1 and at most
    /// [`MAXIMUM_SUPER_SPEED_PORTS`]. Ports are numbered from 1.
    #[doc(alias = "bNbrPorts")]
    ports: u8,
    /// `wHubCharacteristics` as the hub sent it.
    #[doc(alias = "wHubCharacteristics")]
    characteristics: u16,
    /// `bPwrOn2PwrGood`: how long a port takes from the start of power-on until its power is
    /// good, in units of 2 milliseconds.
    #[doc(alias = "bPwrOn2PwrGood")]
    power_on_to_power_good_code: u8,
    /// `bHubContrCurrent`: the most current the hub's controller draws, in units of 4
    /// milliamperes. [`SuperSpeedHubDescriptor::controller_current_milliamperes`] converts it.
    #[doc(alias = "bHubContrCurrent")]
    controller_current_code: u8,
    /// `bHubHdrDecLat`: the hub's header decode latency, in units of 0.1 microsecond.
    #[doc(alias = "bHubHdrDecLat")]
    header_decode_latency_code: u8,
    /// `wHubDelay`: the hub's delay, in nanoseconds.
    #[doc(alias = "wHubDelay")]
    hub_delay_nanoseconds: u16,
    /// `DeviceRemovable` as the hub sent it, one bit for each port, bit 0 reserved.
    removable: u16,
}

impl SuperSpeedHubDescriptor {
    /// Parse a USB 3 hub descriptor: its twelve bytes (USB 3.2 section 10.15.2.1). A buffer
    /// longer than the descriptor is accepted and its tail ignored.
    ///
    /// # Errors
    ///
    /// [`HubError::Descriptor`] holding [`DescriptorError::Truncated`] when `bytes` holds fewer
    /// than [`SUPER_SPEED_HUB_DESCRIPTOR_BYTES`] bytes, or
    /// [`DescriptorError::NotThatDescriptor`] when `bDescriptorType` is not
    /// [`SUPER_SPEED_HUB_DESCRIPTOR_TYPE`] or `bDescLength` is shorter than that layout.
    /// [`HubError::SuperSpeedPortsPastMaximum`] for a hub that declares more than
    /// [`MAXIMUM_SUPER_SPEED_PORTS`] ports, and [`HubError::NoPorts`] for zero ports.
    ///
    /// # Examples
    ///
    /// The USB 3 hub descriptor of a four-port hub, as it sent it:
    ///
    /// ```
    /// use universal_serial_bus_host::hub::{
    ///     OverCurrentProtection, PowerSwitching, SuperSpeedHubDescriptor,
    /// };
    ///
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let hub = SuperSpeedHubDescriptor::parse(&[
    ///     12, 0x2a, 4, 0x09, 0, 50, 2, 2, 0xc8, 0, 0, 0,
    /// ])?;
    /// assert_eq!(hub.ports(), 4);
    /// assert_eq!(hub.power_switching(), PowerSwitching::Individual);
    /// assert_eq!(hub.over_current_protection(), OverCurrentProtection::Individual);
    /// assert_eq!(hub.controller_current_milliamperes(), 8);
    /// assert_eq!(hub.header_decode_latency_nanoseconds(), 200);
    /// assert_eq!(hub.hub_delay_nanoseconds(), 200);
    /// # Ok(())
    /// # }
    /// ```
    pub fn parse(bytes: &[u8]) -> Result<SuperSpeedHubDescriptor, HubError> {
        if bytes.len() < SUPER_SPEED_HUB_DESCRIPTOR_BYTES {
            return Err(DescriptorError::Truncated.into());
        }
        if bytes[1] != SUPER_SPEED_HUB_DESCRIPTOR_TYPE {
            return Err(DescriptorError::NotThatDescriptor.into());
        }
        let ports = bytes[2];
        if ports == 0 {
            return Err(HubError::NoPorts);
        }
        if ports > MAXIMUM_SUPER_SPEED_PORTS {
            return Err(HubError::SuperSpeedPortsPastMaximum { ports });
        }
        let declared_length = usize::from(bytes[0]);
        if declared_length < SUPER_SPEED_HUB_DESCRIPTOR_BYTES || declared_length > bytes.len() {
            return Err(DescriptorError::NotThatDescriptor.into());
        }
        Ok(SuperSpeedHubDescriptor {
            ports,
            characteristics: u16::from_le_bytes([bytes[3], bytes[4]]),
            power_on_to_power_good_code: bytes[5],
            controller_current_code: bytes[6],
            header_decode_latency_code: bytes[7],
            hub_delay_nanoseconds: u16::from_le_bytes([bytes[8], bytes[9]]),
            removable: u16::from_le_bytes([bytes[10], bytes[11]]),
        })
    }

    /// `bNbrPorts`: how many downstream ports the hub has, at least 1 and at most
    /// [`MAXIMUM_SUPER_SPEED_PORTS`].
    #[doc(alias = "bNbrPorts")]
    #[must_use]
    pub const fn ports(&self) -> u8 {
        self.ports
    }

    /// `wHubCharacteristics` as the hub sent it. Bits 15:5 are reserved in the USB 3 descriptor
    /// (USB 3.2 Table 10-5): the USB 2.0 descriptor's think time and port indicator bits have no
    /// meaning here.
    #[doc(alias = "wHubCharacteristics")]
    #[must_use]
    pub const fn characteristics(&self) -> u16 {
        self.characteristics
    }

    /// `bPwrOn2PwrGood`: how long a port takes from the start of power-on until its power is
    /// good, in units of 2 milliseconds.
    #[doc(alias = "bPwrOn2PwrGood")]
    #[must_use]
    pub const fn power_on_to_power_good_code(&self) -> u8 {
        self.power_on_to_power_good_code
    }

    /// How long a port takes from the start of power-on until its power is good, in
    /// milliseconds: twice `bPwrOn2PwrGood`.
    pub const fn power_on_to_power_good_milliseconds(&self) -> u16 {
        self.power_on_to_power_good_code as u16 * 2
    }

    /// `bHubContrCurrent`: the most current the hub's controller draws, in units of 4
    /// milliamperes. [`SuperSpeedHubDescriptor::controller_current_milliamperes`] converts it.
    #[doc(alias = "bHubContrCurrent")]
    #[must_use]
    pub const fn controller_current_code(&self) -> u8 {
        self.controller_current_code
    }

    /// The most current the hub's controller draws, in milliamperes: four times
    /// `bHubContrCurrent`, whose unit differs from the USB 2.0 descriptor's (USB 3.2 section
    /// 10.15.2.1).
    pub const fn controller_current_milliamperes(&self) -> u16 {
        self.controller_current_code as u16 * 4
    }

    /// `bHubHdrDecLat`: the hub's header decode latency, in units of 0.1 microsecond.
    #[doc(alias = "bHubHdrDecLat")]
    #[must_use]
    pub const fn header_decode_latency_code(&self) -> u8 {
        self.header_decode_latency_code
    }

    /// The hub's header decode latency in nanoseconds: 100 times `bHubHdrDecLat`, whose unit is
    /// 0.1 microsecond.
    pub const fn header_decode_latency_nanoseconds(&self) -> u32 {
        self.header_decode_latency_code as u32 * 100
    }

    /// `wHubDelay`: the hub's delay, in nanoseconds.
    #[doc(alias = "wHubDelay")]
    #[must_use]
    pub const fn hub_delay_nanoseconds(&self) -> u16 {
        self.hub_delay_nanoseconds
    }

    /// How the hub switches its ports' power (`wHubCharacteristics` bits 1:0).
    pub const fn power_switching(&self) -> PowerSwitching {
        match self.characteristics & 0x3 {
            0 => PowerSwitching::Ganged,
            1 => PowerSwitching::Individual,
            _ => PowerSwitching::None,
        }
    }

    /// Whether the hub is part of a compound device (`wHubCharacteristics` bit 2).
    pub const fn is_compound_device(&self) -> bool {
        self.characteristics & 0x4 != 0
    }

    /// How the hub reports an over-current condition (`wHubCharacteristics` bits 4:3).
    pub const fn over_current_protection(&self) -> OverCurrentProtection {
        match (self.characteristics >> 3) & 0x3 {
            0 => OverCurrentProtection::Global,
            1 => OverCurrentProtection::Individual,
            _ => OverCurrentProtection::None,
        }
    }

    /// Whether the device on `port` can be unplugged (`DeviceRemovable`, where a set bit says it
    /// cannot). `None` for a port past [`SuperSpeedHubDescriptor::ports`].
    ///
    /// # Errors
    ///
    /// `None` when `port` is above [`SuperSpeedHubDescriptor::ports`].
    pub const fn is_device_removable(&self, port: NonZeroU8) -> Option<bool> {
        let port = port.get();
        if port > self.ports {
            return None;
        }
        Some(self.removable & (1 << port) == 0)
    }

    /// How many bytes the hub's status change bitmap holds: one bit for the hub and one for each
    /// port, padded to a whole byte (USB 3.2 section 10.13.4). The status change endpoint's
    /// packet must hold at least this many.
    pub const fn status_change_bitmap_size_bytes(&self) -> usize {
        bitmap_size_bytes(self.ports)
    }

    /// **Read the status change endpoint's bitmap** (USB 3.2 section 10.13.4): bit 0 says the
    /// hub's own status changed, and bit `n` that port `n`'s did. The iterator yields each change
    /// in bit order, the hub first. A buffer longer than
    /// [`SuperSpeedHubDescriptor::status_change_bitmap_size_bytes`] is accepted and its tail
    /// ignored.
    ///
    /// # Errors
    ///
    /// [`StatusChangeBitmapError::Truncated`] when `bitmap` holds fewer than
    /// [`SuperSpeedHubDescriptor::status_change_bitmap_size_bytes`] bytes, and
    /// [`StatusChangeBitmapError::PortPastCount`] when a bit past the last port is set.
    pub fn status_changes<'a>(
        &self,
        bitmap: &'a [u8],
    ) -> Result<StatusChanges<'a>, StatusChangeBitmapError> {
        status_changes(self.ports, bitmap)
    }
}

/// **A hub descriptor, of either generation**, from [`parse_hub_descriptor`].
///
/// A hub descriptor depends on its hub's speed for its *length*: a USB 3 hub sends twelve bytes,
/// with the header decode latency, the hub delay and a two-byte `DeviceRemovable` bitmap, where a
/// USB 2.0 hub sends seven header bytes and a bitmap. One entry point reads the one the hub's
/// speed names, and the sum is exhaustive, with no `#[non_exhaustive]`: a speed word this release
/// does not read is refused at the parse, so no value of a generation the crate cannot name can
/// exist.
///
/// It carries only what both tables define identically and a host asks before it knows which hub
/// it has. Everything else, such as the characteristic fields, [`HubDescriptor::is_device_removable`],
/// [`HubDescriptor::power_on_to_power_good_milliseconds`], and the USB 3 current and latency
/// fields, stays on the concrete type, reached by matching once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HubDescriptors {
    /// The descriptor of a low-, full- or high-speed hub ([`HubDescriptor`]).
    HighSpeed(HubDescriptor),
    /// The descriptor of a USB 3 hub ([`SuperSpeedHubDescriptor`]).
    SuperSpeed(SuperSpeedHubDescriptor),
}

impl HubDescriptors {
    /// `bNbrPorts`: how many downstream ports the hub has, at least 1.
    #[must_use]
    pub const fn ports(&self) -> u8 {
        match self {
            HubDescriptors::HighSpeed(hub) => hub.ports(),
            HubDescriptors::SuperSpeed(hub) => hub.ports(),
        }
    }

    /// How many bytes the hub's status change bitmap holds: one bit for the hub and one for each
    /// port, padded to a whole byte.
    #[must_use]
    pub const fn status_change_bitmap_size_bytes(&self) -> usize {
        match self {
            HubDescriptors::HighSpeed(hub) => hub.status_change_bitmap_size_bytes(),
            HubDescriptors::SuperSpeed(hub) => hub.status_change_bitmap_size_bytes(),
        }
    }

    /// **Read the status change endpoint's bitmap** (USB 2.0 section 11.12.4, USB 3.2 section
    /// 10.13.4): bit 0 says the hub's own status changed, and bit `n` that port `n`'s did. The
    /// iterator yields each change in bit order, the hub first.
    ///
    /// # Errors
    ///
    /// [`StatusChangeBitmapError::Truncated`] when `bitmap` holds fewer than
    /// [`HubDescriptors::status_change_bitmap_size_bytes`] bytes, and
    /// [`StatusChangeBitmapError::PortPastCount`] when a bit past the last port is set.
    pub fn status_changes<'a>(
        &self,
        bitmap: &'a [u8],
    ) -> Result<StatusChanges<'a>, StatusChangeBitmapError> {
        match self {
            HubDescriptors::HighSpeed(hub) => hub.status_changes(bitmap),
            HubDescriptors::SuperSpeed(hub) => hub.status_changes(bitmap),
        }
    }
}

/// **Read a hub descriptor of a hub at `speed`** (USB 2.0 section 11.23.2.1, USB 3.2 section
/// 10.15.2.1).
///
/// [`Speed::Low`], [`Speed::Full`] and [`Speed::High`] read the USB 2.0 descriptor and answer
/// [`HubDescriptors::HighSpeed`]; [`Speed::Super`] reads the USB 3 descriptor and answers
/// [`HubDescriptors::SuperSpeed`]. A host picks the `wValue` type of `GetHubDescriptor` by the
/// speed it already has, with [`get_hub_descriptor`](super::get_hub_descriptor) and
/// [`get_super_speed_hub_descriptor`](super::get_super_speed_hub_descriptor).
///
/// # Errors
///
/// [`HubError::Descriptor`] for what the descriptor's own parse refuses, and
/// [`HubError::UnknownSpeed`] for a speed word this release does not read, refused before a byte
/// of the reply is read.
///
/// # Examples
///
/// QEMU's eight-port `usb-hub`, and the four-port USB 3 hub of `tests/fixtures/0bda-0411`:
///
/// ```
/// use universal_serial_bus_host::descriptor::Speed;
/// use universal_serial_bus_host::hub::{HubDescriptor, HubDescriptors, parse_hub_descriptor};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let high = parse_hub_descriptor(Speed::High, &[10, 0x29, 8, 0x0a, 0, 1, 0, 0, 0, 0xff])?;
/// assert_eq!(high, HubDescriptors::HighSpeed(HubDescriptor::parse(&[10, 0x29, 8, 0x0a, 0, 1, 0, 0, 0, 0xff])?));
/// assert_eq!(high.ports(), 8);
/// let super_speed = parse_hub_descriptor(
///     Speed::Super,
///     &[12, 0x2a, 4, 0x09, 0, 50, 2, 2, 0xc8, 0, 0, 0],
/// )?;
/// assert_eq!(super_speed.ports(), 4);
/// # Ok(())
/// # }
/// ```
pub fn parse_hub_descriptor(speed: Speed, bytes: &[u8]) -> Result<HubDescriptors, HubError> {
    match speed {
        Speed::Low | Speed::Full | Speed::High => {
            HubDescriptor::parse(bytes).map(HubDescriptors::HighSpeed)
        }
        Speed::Super => SuperSpeedHubDescriptor::parse(bytes).map(HubDescriptors::SuperSpeed),
        // `Speed` is `non_exhaustive`, so the next variant lands here, and this is the refusal it
        // lands on: the crate cannot say which port layout or which descriptor its hub has. No
        // value can reach the arm in this release, so nothing tests it.
        #[allow(unreachable_patterns)]
        other => Err(HubError::UnknownSpeed { speed: other }),
    }
}

/// **One change the status change bitmap reports.**
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusChange {
    /// The hub's own status changed (bit 0): read it with [`get_hub_status`].
    Hub,
    /// A port's status changed: read it with [`get_port_status`].
    Port(NonZeroU8),
}

/// **The changes a status change bitmap reports**, in bit order, from
/// [`HubDescriptor::status_changes`], which has already refused a bit past the last port.
#[derive(Debug, Clone)]
pub struct StatusChanges<'a> {
    /// The bytes of the bitmap after the one being read; the bitmap is exactly as long as the
    /// hub's port count needs.
    rest: &'a [u8],
    /// The index in the bitmap of the byte being read.
    byte: usize,
    /// The bits of that byte not yet yielded.
    pending: u8,
}

impl Iterator for StatusChanges<'_> {
    type Item = StatusChange;

    fn next(&mut self) -> Option<StatusChange> {
        loop {
            if self.pending != 0 {
                let bit = self.pending.trailing_zeros() as usize;
                self.pending &= self.pending - 1;
                let number = (self.byte * 8 + bit) as u8;
                return Some(match NonZeroU8::new(number) {
                    Some(port) => StatusChange::Port(port),
                    None => StatusChange::Hub,
                });
            }
            let (&next, rest) = self.rest.split_first()?;
            self.rest = rest;
            self.byte += 1;
            self.pending = next;
        }
    }
}

impl core::iter::FusedIterator for StatusChanges<'_> {}

#[cfg(test)]
mod accessor_tests {
    use super::*;

    /// **Each accessor of `HubDescriptor` answers the field it is named for**, each held at a value of its own.
    #[test]
    fn the_hub_descriptor_accessors_answer_their_fields() {
        let value = HubDescriptor {
            removable: [0; BITMAP_MAXIMUM_BYTES],
            ports: 10,
            characteristics: 307,
            power_on_to_power_good_code: 24,
            controller_current_milliamperes: 31,
        };
        assert_eq!(value.ports(), 10);
        assert_eq!(value.characteristics(), 307);
        assert_eq!(value.power_on_to_power_good_code(), 24);
        assert_eq!(value.controller_current_milliamperes(), 31);
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use std::vec::Vec;

    use super::*;

    /// QEMU's eight-port `usb-hub`, and the four-port USB 3 hub that `tests/fixtures/0bda-0411`
    /// sent.
    const QEMU_HUB_DESCRIPTOR: [u8; 10] = [0x0a, 0x29, 8, 0x0a, 0, 1, 0, 0, 0, 0xff];
    const CAPTURED_SUPER_SPEED_HUB_DESCRIPTOR: [u8; 12] =
        [12, 0x2a, 4, 0x09, 0, 50, 2, 2, 0xc8, 0, 0, 0];

    /// **The descriptor read answers the descriptor the hub's speed names**, and refuses the
    /// other generation the way every wrong-type parse in the crate does.
    #[test]
    fn a_hub_descriptor_is_read_by_the_speed_its_hub_reports() {
        let high_speed = parse_hub_descriptor(Speed::High, &QEMU_HUB_DESCRIPTOR).unwrap();
        for speed in [Speed::Low, Speed::Full] {
            assert_eq!(
                parse_hub_descriptor(speed, &QEMU_HUB_DESCRIPTOR),
                Ok(high_speed),
                "{speed:?}"
            );
        }
        let super_speed =
            parse_hub_descriptor(Speed::Super, &CAPTURED_SUPER_SPEED_HUB_DESCRIPTOR).unwrap();
        assert_eq!(super_speed.ports(), 4);

        let not_that = Err(HubError::Descriptor(DescriptorError::NotThatDescriptor));
        assert_eq!(
            parse_hub_descriptor(Speed::High, &CAPTURED_SUPER_SPEED_HUB_DESCRIPTOR),
            not_that
        );
        // Twelve bytes of a USB 2.0 descriptor, offered at SuperSpeed.
        let usb2_twelve = [12, 0x29, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        assert_eq!(parse_hub_descriptor(Speed::Super, &usb2_twelve), not_that);
    }

    /// **The sum answers the three questions both tables define alike**, on one descriptor of
    /// each generation.
    #[test]
    fn the_hub_descriptor_sum_answers_ports_and_changes() {
        let high_speed = parse_hub_descriptor(Speed::High, &QEMU_HUB_DESCRIPTOR).unwrap();
        let super_speed =
            parse_hub_descriptor(Speed::Super, &CAPTURED_SUPER_SPEED_HUB_DESCRIPTOR).unwrap();
        assert_eq!(
            (
                high_speed.ports(),
                high_speed.status_change_bitmap_size_bytes()
            ),
            (8, 2)
        );
        assert_eq!(
            (
                super_speed.ports(),
                super_speed.status_change_bitmap_size_bytes()
            ),
            (4, 1)
        );
        let third = NonZeroU8::new(3).unwrap();
        assert_eq!(
            high_speed
                .status_changes(&[0x08, 0x00])
                .unwrap()
                .collect::<Vec<_>>(),
            [StatusChange::Port(third)]
        );
        assert_eq!(
            super_speed
                .status_changes(&[0x08])
                .unwrap()
                .collect::<Vec<_>>(),
            [StatusChange::Port(third)]
        );
        assert_eq!(
            super_speed.status_changes(&[0x20]).unwrap_err(),
            StatusChangeBitmapError::PortPastCount { port: 5, ports: 4 }
        );
        assert_eq!(
            high_speed.status_changes(&[0x00]).unwrap_err(),
            StatusChangeBitmapError::Truncated {
                received_length_bytes: 1,
                bitmap_size_bytes: 2
            }
        );
    }
}
