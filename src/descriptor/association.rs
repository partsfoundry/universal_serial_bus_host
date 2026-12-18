//! **Interface associations and `SuperSpeed` endpoint companions**: the descriptors that group
//! a composite device's interfaces into one function, and that say how many packets a
//! `SuperSpeed` endpoint moves in one burst.
//!
//! [`ConfigurationWalk`](super::ConfigurationWalk) reads both from a configuration, and
//! [`interfaces_in_association`] groups the interfaces an association covers.

use super::{
    ConfigurationWalk, DescriptorError, INTERFACE_ASSOCIATION,
    INTERFACE_ASSOCIATION_DESCRIPTOR_BYTES, InterfaceDescriptor, SUPER_SPEED_ENDPOINT_COMPANION,
    SUPER_SPEED_ENDPOINT_COMPANION_DESCRIPTOR_BYTES, WalkedDescriptor,
};

/// **An interface association descriptor** (Interface Association Descriptor ECN to USB 2.0):
/// the interfaces of one function, grouped so a composite device's function is not split into
/// separate devices. It lies immediately before the first interface it describes. Only
/// [`InterfaceAssociationDescriptor::parse`] and [`ConfigurationWalk`] build one, and its fields
/// are private, each read through a method named for it.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct InterfaceAssociationDescriptor {
    /// `bFirstInterface`: the number of the first interface in the association.
    #[doc(alias = "bFirstInterface")]
    first_interface: u8,
    /// `bInterfaceCount`: how many contiguous interfaces the association groups, alternate
    /// settings not counted.
    #[doc(alias = "bInterfaceCount")]
    interface_count: u8,
    /// `bFunctionClass`, the class code of the function the association groups.
    class: u8,
    /// `bFunctionSubClass`, read with [`InterfaceAssociationDescriptor::class`].
    #[doc(alias = "bFunctionSubClass")]
    subclass: u8,
    /// `bFunctionProtocol`, read with [`InterfaceAssociationDescriptor::class`] and
    /// [`InterfaceAssociationDescriptor::subclass`].
    #[doc(alias = "bFunctionProtocol")]
    protocol: u8,
    /// `iFunction`: the index of the string descriptor naming the function, zero for none.
    #[doc(alias = "iFunction")]
    string_index: u8,
}

impl InterfaceAssociationDescriptor {
    /// `bFirstInterface`: the number of the first interface in the association.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "bFirstInterface")]
    #[must_use]
    pub const fn first_interface(&self) -> u8 {
        self.first_interface
    }

    /// `bInterfaceCount`: how many contiguous interfaces the association groups, alternate
    /// settings not counted.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "bInterfaceCount")]
    #[must_use]
    pub const fn interfaces(&self) -> u8 {
        self.interface_count
    }

    /// `bFunctionClass`, the class code of the function the association groups.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn class(&self) -> u8 {
        self.class
    }

    /// `bFunctionSubClass`, read with [`InterfaceAssociationDescriptor::class`].
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "bFunctionSubClass")]
    #[must_use]
    pub const fn subclass(&self) -> u8 {
        self.subclass
    }

    /// `bFunctionProtocol`, read with [`InterfaceAssociationDescriptor::class`] and
    /// [`InterfaceAssociationDescriptor::subclass`].
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "bFunctionProtocol")]
    #[must_use]
    pub const fn protocol(&self) -> u8 {
        self.protocol
    }

    /// `iFunction`: the index of the string descriptor naming the function, zero for none.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "iFunction")]
    #[must_use]
    pub const fn string_index(&self) -> u8 {
        self.string_index
    }
}

impl InterfaceAssociationDescriptor {
    /// Parse an interface association descriptor, all
    /// [`INTERFACE_ASSOCIATION_DESCRIPTOR_BYTES`] of it.
    ///
    /// # Errors
    ///
    /// [`DescriptorError::Truncated`] when `bytes` holds fewer than
    /// [`INTERFACE_ASSOCIATION_DESCRIPTOR_BYTES`] bytes, and
    /// [`DescriptorError::NotThatDescriptor`] when `bDescriptorType` is not
    /// [`INTERFACE_ASSOCIATION`] or `bLength` is shorter than the layout.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::DescriptorError;
    /// use universal_serial_bus_host::descriptor::InterfaceAssociationDescriptor;
    ///
    /// fn main() -> Result<(), DescriptorError> {
    ///     // Interfaces 0 and 1 form a video function.
    ///     let association = InterfaceAssociationDescriptor::parse(&[8, 0x0b, 0, 2, 0x0e, 3, 0, 5])?;
    ///     assert_eq!(
    ///         (association.first_interface(), association.interfaces(), association.class()),
    ///         (0, 2, 0x0e),
    ///     );
    ///     assert!(association.interface_numbers().eq([0, 1]));
    ///     Ok(())
    /// }
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn parse(bytes: &[u8]) -> Result<InterfaceAssociationDescriptor, DescriptorError> {
        if bytes.len() < INTERFACE_ASSOCIATION_DESCRIPTOR_BYTES {
            return Err(DescriptorError::Truncated);
        }
        if (bytes[0] as usize) < INTERFACE_ASSOCIATION_DESCRIPTOR_BYTES
            || bytes[1] != INTERFACE_ASSOCIATION
        {
            return Err(DescriptorError::NotThatDescriptor);
        }
        Ok(InterfaceAssociationDescriptor::from_layout(bytes))
    }

    /// Read the fields of bytes already checked to hold the layout.
    pub(super) fn from_layout(bytes: &[u8]) -> InterfaceAssociationDescriptor {
        InterfaceAssociationDescriptor {
            first_interface: bytes[2],
            interface_count: bytes[3],
            class: bytes[4],
            subclass: bytes[5],
            protocol: bytes[6],
            string_index: bytes[7],
        }
    }

    /// The interface numbers the association groups, in number order: `bFirstInterface` and the
    /// next `bInterfaceCount - 1` numbers, or nothing for a count of zero. A count that runs past
    /// 255 stops at 255, since an interface number is one byte.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::descriptor::InterfaceAssociationDescriptor;
    ///
    /// # fn main() -> Result<(), universal_serial_bus_host::DescriptorError> {
    /// let association = InterfaceAssociationDescriptor::parse(&[8, 0x0b, 2, 3, 1, 2, 0, 0])?;
    /// assert!(association.interface_numbers().eq([2, 3, 4]));
    /// # Ok(())
    /// # }
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn interface_numbers(&self) -> InterfaceNumbers {
        let first = self.first_interface;
        let count = self.interface_count;
        InterfaceNumbers {
            next: first,
            last: first.saturating_add(count.saturating_sub(1)),
            done: count == 0,
        }
    }
}

/// **The interface numbers an interface association covers**, in number order, built by
/// [`InterfaceAssociationDescriptor::interface_numbers`]. It yields `bFirstInterface` through the
/// next `bInterfaceCount - 1` numbers, and nothing for a count of zero. It never runs past 255,
/// since an interface number is one byte.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InterfaceNumbers {
    next: u8,
    last: u8,
    done: bool,
}

impl Iterator for InterfaceNumbers {
    type Item = u8;

    fn next(&mut self) -> Option<u8> {
        if self.done || self.next > self.last {
            return None;
        }
        let number = self.next;
        if number == self.last {
            self.done = true;
        } else {
            self.next = number + 1;
        }
        Some(number)
    }
}

impl core::iter::FusedIterator for InterfaceNumbers {}

/// **A `SuperSpeed` endpoint companion descriptor** (USB 3.2 section 9.6.7): an endpoint's
/// maximum burst, a bulk endpoint's stream count, an isochronous endpoint's burst multiplier, and
/// a periodic endpoint's bytes in a service interval. It immediately follows the endpoint
/// descriptor it describes. Only
/// [`SuperSpeedEndpointCompanionDescriptor::parse`] and [`ConfigurationWalk`] build one, and its
/// fields are private, each read through a method named for it.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct SuperSpeedEndpointCompanionDescriptor {
    /// `bMaxBurst`: how many packets beyond the first the endpoint may send in one burst.
    #[doc(alias = "bMaxBurst")]
    maximum_burst_code: u8,
    /// `bmAttributes`, whose layout depends on the endpoint's transfer type. For a bulk endpoint,
    /// bits 4:0 are `MaxStreams` and bits 7:5 are reserved. For an isochronous endpoint, bits 1:0
    /// are `Mult`, bit 7 says a `SuperSpeedPlus` isochronous companion follows, and bits 6:2 are
    /// reserved. For a control or interrupt endpoint every bit is reserved.
    #[doc(alias = "bmAttributes")]
    attributes: u8,
    /// (`bytes_per_interval`, `wBytesPerInterval` in USB 3.2 Table 9-18): the maximum bytes an
    /// isochronous or interrupt endpoint moves in one service interval, zero for a bulk endpoint.
    #[doc(alias = "wBytesPerInterval")]
    bytes_per_interval: u16,
}

impl SuperSpeedEndpointCompanionDescriptor {
    /// `bMaxBurst`: how many packets beyond the first the endpoint may send in one burst, so a
    /// burst holds at most this code plus one packets.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "bMaxBurst")]
    #[must_use]
    pub const fn maximum_burst_code(&self) -> u8 {
        self.maximum_burst_code
    }

    /// `bmAttributes`, whose layout depends on the endpoint's transfer type. For a bulk endpoint,
    /// bits 4:0 are `MaxStreams` and bits 7:5 are reserved. For an isochronous endpoint, bits 1:0
    /// are `Mult`, bit 7 says a `SuperSpeedPlus` isochronous companion follows, and bits 6:2 are
    /// reserved. For a control or interrupt endpoint every bit is reserved.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "bmAttributes")]
    #[must_use]
    pub const fn attributes(&self) -> u8 {
        self.attributes
    }

    /// (`bytes_per_interval`, `wBytesPerInterval` in USB 3.2 Table 9-18): the maximum bytes an
    /// isochronous or interrupt endpoint moves in one service interval, zero for a bulk endpoint.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "wBytesPerInterval")]
    #[must_use]
    pub const fn bytes_per_interval(&self) -> u16 {
        self.bytes_per_interval
    }

    /// `MaxStreams`: how many streams a bulk endpoint supports, from bits 4:0 of `bmAttributes`,
    /// as the encoded count: a value of `n` here means `2^n` streams, and 0 means none. It is
    /// meaningful only for a bulk endpoint; for another transfer type these bits hold other
    /// fields or are reserved.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "MaxStreams")]
    #[must_use]
    pub const fn maximum_streams_code(&self) -> u8 {
        self.attributes & 0x1f
    }

    /// `Mult`: one less than the most bursts an isochronous endpoint sends in a service interval,
    /// from bits 1:0 of `bmAttributes`. The endpoint moves at most `bMaxBurst + 1` packets times
    /// `Mult + 1` per interval, and a host programs it into the endpoint context (the Extensible
    /// Host Controller Interface's `Mult` field). It is meaningful only for an isochronous
    /// endpoint; for another transfer type these bits hold other fields or are reserved.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "Mult")]
    #[must_use]
    pub const fn isochronous_multiplier_code(&self) -> u8 {
        self.attributes & 0b11
    }
}

impl SuperSpeedEndpointCompanionDescriptor {
    /// Parse a `SuperSpeed` endpoint companion descriptor, all
    /// [`SUPER_SPEED_ENDPOINT_COMPANION_DESCRIPTOR_BYTES`] of it.
    ///
    /// # Errors
    ///
    /// [`DescriptorError::Truncated`] when `bytes` holds fewer than
    /// [`SUPER_SPEED_ENDPOINT_COMPANION_DESCRIPTOR_BYTES`] bytes, and
    /// [`DescriptorError::NotThatDescriptor`] when `bDescriptorType` is not
    /// [`SUPER_SPEED_ENDPOINT_COMPANION`] or `bLength` is shorter than the layout.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::DescriptorError;
    /// use universal_serial_bus_host::descriptor::SuperSpeedEndpointCompanionDescriptor;
    ///
    /// fn main() -> Result<(), DescriptorError> {
    ///     // Eight packets per burst, no streams, no bytes per interval: a bulk endpoint.
    ///     let companion = SuperSpeedEndpointCompanionDescriptor::parse(&[6, 0x30, 8, 0, 0, 0])?;
    ///     assert_eq!(
    ///         (companion.maximum_burst_code(), companion.maximum_streams_code()),
    ///         (8, 0),
    ///     );
    ///     Ok(())
    /// }
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn parse(bytes: &[u8]) -> Result<SuperSpeedEndpointCompanionDescriptor, DescriptorError> {
        if bytes.len() < SUPER_SPEED_ENDPOINT_COMPANION_DESCRIPTOR_BYTES {
            return Err(DescriptorError::Truncated);
        }
        if (bytes[0] as usize) < SUPER_SPEED_ENDPOINT_COMPANION_DESCRIPTOR_BYTES
            || bytes[1] != SUPER_SPEED_ENDPOINT_COMPANION
        {
            return Err(DescriptorError::NotThatDescriptor);
        }
        Ok(SuperSpeedEndpointCompanionDescriptor::from_layout(bytes))
    }

    /// Read the fields of bytes already checked to hold the layout.
    pub(super) fn from_layout(bytes: &[u8]) -> SuperSpeedEndpointCompanionDescriptor {
        SuperSpeedEndpointCompanionDescriptor {
            maximum_burst_code: bytes[2],
            attributes: bytes[3],
            bytes_per_interval: u16::from_le_bytes([bytes[4], bytes[5]]),
        }
    }
}

/// **The interfaces an interface association describes**, read from a configuration: each
/// interface descriptor whose number the association's `bFirstInterface` and `bInterfaceCount`
/// cover, in the order the configuration lists them, every alternate setting included. A walk
/// that refuses yields the refusal and ends. Built by [`interfaces_in_association`].
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone)]
pub struct AssociationInterfaces<'a> {
    walk: ConfigurationWalk<'a>,
    first_interface: u8,
    interface_count: u8,
    done: bool,
}

impl<'a> Iterator for AssociationInterfaces<'a> {
    type Item = Result<InterfaceDescriptor, DescriptorError>;

    fn next(&mut self) -> Option<Result<InterfaceDescriptor, DescriptorError>> {
        if self.done {
            return None;
        }
        loop {
            let descriptor = match self.walk.next()? {
                Ok(descriptor) => descriptor,
                Err(refusal) => {
                    self.done = true;
                    return Some(Err(refusal));
                }
            };
            if let WalkedDescriptor::Interface(interface) = descriptor {
                let first = self.first_interface;
                let last = first.saturating_add(self.interface_count.saturating_sub(1));
                if self.interface_count != 0
                    && interface.number() >= first
                    && interface.number() <= last
                {
                    return Some(Ok(interface));
                }
            }
        }
    }
}

impl core::iter::FusedIterator for AssociationInterfaces<'_> {}

/// **The interfaces one interface association describes**, read from `configuration`: a function
/// that groups the interfaces of a composite device's function by its interface association
/// descriptor (IAD). It walks the
/// configuration and yields each interface descriptor whose number the association covers, in
/// the order the device sent them, every alternate setting included. A configuration the walk
/// refuses is refused here with the same [`DescriptorError`], and a refusal reached during the
/// walk is yielded and ends it.
///
/// # Errors
///
/// What [`ConfigurationWalk::new`] refuses: [`DescriptorError::Truncated`],
/// [`DescriptorError::NotThatDescriptor`] and [`DescriptorError::Incomplete`].
///
/// # Examples
///
/// ```
/// use universal_serial_bus_host::DescriptorError;
/// use universal_serial_bus_host::descriptor::{
///     InterfaceAssociationDescriptor, interfaces_in_association,
/// };
///
/// fn main() -> Result<(), DescriptorError> {
///     let configuration = [
///         9, 2, 35, 0, 2, 1, 0, 0x80, 50, // configuration 1, 35 bytes
///         8, 0x0b, 0, 2, 0x01, 0x02, 0, 0, // interfaces 0 and 1 are one function
///         9, 4, 0, 0, 0, 1, 2, 0, 0, // interface 0
///         9, 4, 1, 0, 0, 1, 2, 0, 0, // interface 1
///     ];
///     let association = InterfaceAssociationDescriptor::parse(&configuration[9..17])?;
///     let interfaces: Vec<u8> = interfaces_in_association(&configuration, &association)?
///         .map(|interface| interface.map(|interface| interface.number()))
///         .collect::<Result<_, _>>()?;
///     assert_eq!(interfaces, [0, 1]);
///     Ok(())
/// }
/// ```
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub fn interfaces_in_association<'a>(
    configuration: &'a [u8],
    association: &InterfaceAssociationDescriptor,
) -> Result<AssociationInterfaces<'a>, DescriptorError> {
    Ok(AssociationInterfaces {
        walk: ConfigurationWalk::new(configuration)?,
        first_interface: association.first_interface(),
        interface_count: association.interfaces(),
        done: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The interface association parser reads each field from its byte, lists the interfaces it
    /// covers, and refuses a short or wrong descriptor.
    #[test]
    fn an_interface_association_reads_its_fields_and_interfaces() {
        let association =
            InterfaceAssociationDescriptor::parse(&[8, 0x0b, 2, 3, 0x0e, 3, 2, 9]).unwrap();
        assert_eq!(association.first_interface(), 2);
        assert_eq!(association.interfaces(), 3);
        assert_eq!((association.class(), association.subclass()), (0x0e, 3));
        assert_eq!((association.protocol(), association.string_index()), (2, 9));
        assert!(association.interface_numbers().eq([2, 3, 4]));
        let empty = InterfaceAssociationDescriptor::parse(&[8, 0x0b, 0, 0, 0, 0, 0, 0]).unwrap();
        assert_eq!(empty.interface_numbers().next(), None);
        assert_eq!(
            InterfaceAssociationDescriptor::parse(&[8, 0x0b, 0, 1, 0, 0, 0]),
            Err(DescriptorError::Truncated)
        );
        assert_eq!(
            InterfaceAssociationDescriptor::parse(&[7, 0x0b, 0, 1, 0, 0, 0, 0]),
            Err(DescriptorError::NotThatDescriptor)
        );
    }

    /// A `SuperSpeed` companion reads its burst, attributes and interval, and refuses a short or
    /// wrong descriptor.
    #[test]
    fn a_superspeed_companion_reads_its_fields() {
        let companion =
            SuperSpeedEndpointCompanionDescriptor::parse(&[6, 0x30, 8, 0x12, 0x34, 0x12]).unwrap();
        assert_eq!(companion.maximum_burst_code(), 8);
        assert_eq!(companion.attributes(), 0x12);
        assert_eq!(companion.maximum_streams_code(), 0x12);
        assert_eq!(companion.isochronous_multiplier_code(), 2);
        assert_eq!(companion.bytes_per_interval(), 0x1234);
        // An isochronous companion: `Mult` 1 in bits 1:0 and the `SuperSpeedPlus` flag in bit 7.
        let isochronous =
            SuperSpeedEndpointCompanionDescriptor::parse(&[6, 0x30, 2, 0x81, 0, 0x0c]).unwrap();
        assert_eq!(isochronous.isochronous_multiplier_code(), 1);
        assert_eq!(isochronous.attributes(), 0x81);
        assert_eq!(
            SuperSpeedEndpointCompanionDescriptor::parse(&[6, 0x30, 8, 0, 0]),
            Err(DescriptorError::Truncated)
        );
        assert_eq!(
            SuperSpeedEndpointCompanionDescriptor::parse(&[5, 0x30, 8, 0, 0, 0]),
            Err(DescriptorError::NotThatDescriptor)
        );
    }

    /// The typed walk yields an interface association as itself and pairs a companion with the
    /// endpoint before it, and the grouping function yields that association's interfaces.
    #[test]
    fn an_association_and_a_companion_are_read_by_the_typed_walk() {
        let configuration = [
            9, 2, 48, 0, 2, 1, 0, 0x80, 50, // configuration
            8, 0x0b, 0, 2, 0x01, 0x02, 0, 0, // interfaces 0 and 1 are one function
            9, 4, 0, 0, 1, 0xff, 0, 0, 0, // interface 0
            7, 5, 0x81, 2, 0, 2, 0, // endpoint 1 IN, bulk
            6, 0x30, 8, 0, 0, 0, // its companion
            9, 4, 1, 0, 0, 0xff, 0, 0, 0, // interface 1
        ];
        assert_eq!(configuration.len(), 48);
        let mut companions = 0;
        let mut association = None;
        for descriptor in ConfigurationWalk::new(&configuration).unwrap() {
            match descriptor.unwrap() {
                WalkedDescriptor::InterfaceAssociation(found) => association = Some(found),
                WalkedDescriptor::EndpointCompanion {
                    endpoint_descriptor,
                    companion_descriptor,
                } => {
                    assert_eq!(endpoint_descriptor.number(), 1);
                    assert_eq!(companion_descriptor.maximum_burst_code(), 8);
                    companions += 1;
                }
                _ => {}
            }
        }
        assert_eq!(companions, 1);
        let association = association.expect("an interface association");
        assert!(
            interfaces_in_association(&configuration, &association)
                .unwrap()
                .map(|interface| interface.unwrap().number())
                .eq([0, 1])
        );
        // An association that covers no interface groups nothing.
        let none = InterfaceAssociationDescriptor::parse(&[8, 0x0b, 0, 0, 0, 0, 0, 0]).unwrap();
        assert_eq!(
            interfaces_in_association(&configuration, &none)
                .unwrap()
                .count(),
            0
        );
        // A malformed interface beneath the header ends the grouping with its refusal.
        let mut malformed = configuration;
        malformed[17] = 8;
        assert!(
            interfaces_in_association(&malformed, &association)
                .unwrap()
                .next()
                .is_some_and(|interface| interface.is_err())
        );
        // A walk that has ended stays ended.
        let mut grouped = interfaces_in_association(&configuration, &association).unwrap();
        while grouped.next().is_some() {}
        assert_eq!(grouped.next(), None);
    }

    /// A companion is read only after an endpoint, and only the first companion after that
    /// endpoint describes it; a companion before any endpoint and a second companion come to the
    /// caller whole.
    #[test]
    fn a_companion_is_paired_only_with_the_endpoint_just_before_it() {
        let configuration = [
            9, 2, 37, 0, 1, 1, 0, 0x80, 50, // configuration
            9, 4, 0, 0, 1, 0xff, 0, 0, 0, // interface 0
            7, 5, 0x81, 2, 0, 2, 0, // endpoint 1 IN
            6, 0x30, 8, 0, 0, 0, // its companion
            6, 0x30, 9, 0, 0, 0, // a second companion, with no endpoint between
        ];
        assert_eq!(configuration.len(), 37);
        let mut paired = 0;
        let mut other = 0;
        for descriptor in ConfigurationWalk::new(&configuration).unwrap() {
            match descriptor.unwrap() {
                WalkedDescriptor::EndpointCompanion {
                    companion_descriptor,
                    ..
                } => {
                    assert_eq!(companion_descriptor.maximum_burst_code(), 8);
                    paired += 1;
                }
                WalkedDescriptor::Other(bytes) if bytes[1] == 0x30 => other += 1,
                _ => {}
            }
        }
        assert_eq!((paired, other), (1, 1));

        let configuration = [
            9, 2, 21, 0, 1, 1, 0, 0x80, 50, // configuration
            6, 0x30, 8, 0, 0, 0, // a companion before any endpoint
            6, 0x30, 9, 0, 0, 0, // and another
        ];
        assert!(
            ConfigurationWalk::new(&configuration)
                .unwrap()
                .all(|descriptor| matches!(descriptor.unwrap(), WalkedDescriptor::Other(_)))
        );
    }

    /// A companion after a class-specific descriptor, or after an interface association, does
    /// not immediately follow its endpoint, so it is paired with none and comes whole.
    #[test]
    fn a_companion_after_another_descriptor_is_not_paired() {
        let after_class_descriptor = [
            9, 2, 33, 0, 1, 1, 0, 0x80, 50, // configuration
            9, 4, 0, 0, 1, 0xff, 0, 0, 0, // interface 0
            7, 5, 0x81, 2, 0, 2, 0, // endpoint 1 IN
            2, 0x25, // a class-specific endpoint descriptor
            6, 0x30, 8, 0, 0, 0, // a companion, not immediately after the endpoint
        ];
        let after_association = [
            9, 2, 39, 0, 1, 1, 0, 0x80, 50, // configuration
            9, 4, 0, 0, 1, 0xff, 0, 0, 0, // interface 0
            7, 5, 0x81, 2, 0, 2, 0, // endpoint 1 IN
            8, 0x0b, 0, 1, 0, 0, 0, 0, // an interface association
            6, 0x30, 8, 0, 0, 0, // a companion, not immediately after the endpoint
        ];
        for configuration in [&after_class_descriptor[..], &after_association[..]] {
            assert_eq!(usize::from(configuration[2]), configuration.len());
            let mut paired = 0;
            let mut whole = 0;
            for descriptor in ConfigurationWalk::new(configuration).unwrap() {
                match descriptor.unwrap() {
                    WalkedDescriptor::EndpointCompanion { .. } => paired += 1,
                    WalkedDescriptor::Other(bytes) if bytes[1] == 0x30 => whole += 1,
                    _ => {}
                }
            }
            assert_eq!((paired, whole), (0, 1));
        }
    }
}
