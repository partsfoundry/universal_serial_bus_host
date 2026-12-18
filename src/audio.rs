//! **An audio function** (USB Audio Device Class 1.0, called version 1.0 below, and USB Audio
//! Device Class 2.0, called version 2.0 below).
//!
//! An audio function is one audio control interface, of class 1 and subclass 1, and one or more
//! audio streaming interfaces, of class 1 and subclass 2. The control interface holds the function's
//! topology as class-specific descriptors: terminals that begin and end a stream of audio, and units
//! that process it between them. Each streaming interface offers alternate settings; setting 0
//! carries no bandwidth, and each later setting carries one format and the isochronous endpoints
//! that move it.
//!
//! - [`find_audio_function`](crate::audio::find_audio_function) matches the function by its interface association descriptor (IAD), or
//!   by its control interface and the streaming interfaces that follow it, and returns its
//!   terminals, units and streaming alternate settings in an [`AudioFunction`](crate::audio::AudioFunction).
//! - [`set_sampling_frequency`](crate::audio::set_sampling_frequency) and [`get_sampling_frequency`](crate::audio::get_sampling_frequency) build the class requests that set and
//!   read the rate: three bytes to an endpoint in version 1.0, four bytes to a clock source
//!   [`Entity`](crate::audio::Entity) in version 2.0.
//! - [`set_mute`](crate::audio::set_mute), [`get_mute`](crate::audio::get_mute), [`set_volume`](crate::audio::set_volume) and [`get_volume`](crate::audio::get_volume) build the feature unit requests
//!   to an [`Entity`](crate::audio::Entity). Version 2.0 reads with `CUR` (0x01) where version 1.0 reads with `GET_CUR`
//!   (0x81).
//! - Each descriptor has its own parser: [`AudioControlHeader`](crate::audio::AudioControlHeader), [`InputTerminal`](crate::audio::InputTerminal),
//!   [`OutputTerminal`](crate::audio::OutputTerminal), [`FeatureUnit`](crate::audio::FeatureUnit), [`MixerUnit`](crate::audio::MixerUnit), [`SelectorUnit`](crate::audio::SelectorUnit), [`ClockSource`](crate::audio::ClockSource),
//!   [`ClockSelector`](crate::audio::ClockSelector), [`StreamingGeneral`](crate::audio::StreamingGeneral), [`AudioFormat`](crate::audio::AudioFormat) and [`StreamingEndpointDescriptor`](crate::audio::StreamingEndpointDescriptor).
//!
//! The audio samples themselves, the transfers, the alternate setting selection and the clock
//! topology beyond the descriptors are the caller's.
//!
//! # Bound
//!
//! The crate allocates nothing, so [`AudioFunction`](crate::audio::AudioFunction) holds a fixed number of each descriptor and
//! refuses a function that holds more: [`MAXIMUM_CONTROL_DESCRIPTORS`](crate::audio::MAXIMUM_CONTROL_DESCRIPTORS),
//! [`MAXIMUM_STREAMING_ALTERNATES`](crate::audio::MAXIMUM_STREAMING_ALTERNATES), [`MAXIMUM_FORMATS`](crate::audio::MAXIMUM_FORMATS) per alternate setting and
//! [`MAXIMUM_ENDPOINTS`](crate::audio::MAXIMUM_ENDPOINTS) per alternate setting. These bounds hold every device the module has met;
//! a larger function is refused rather than silently truncated.

use crate::descriptor::{
    ConfigurationWalk, DescriptorError, EndpointDescriptor, InterfaceAssociationDescriptor,
    InterfaceDescriptor, TransferType, WalkedDescriptor,
};
use crate::request::{Direction, Recipient, RequestKind, RequestType, SetupPacket};
mod descriptor;
pub use descriptor::*;

/// The audio interface class (version 1.0 section 4.2, version 2.0 section 4.1).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "AUDIO")]
pub const CLASS_AUDIO: u8 = 0x01;
/// The audio control interface subclass (version 1.0 section 4.2, version 2.0 section 4.1).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "AUDIOCONTROL")]
pub const SUBCLASS_AUDIO_CONTROL: u8 = 0x01;
/// The audio streaming interface subclass (version 1.0 section 4.5, version 2.0 section 4.1).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "AUDIOSTREAMING")]
pub const SUBCLASS_AUDIO_STREAMING: u8 = 0x02;

/// The protocol code of version 1.0 at an audio interface (version 1.0 section 4.2: no class-specific
/// protocol).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "UAC_VERSION_1")]
#[doc(alias = "PR_PROTOCOL_UNDEFINED")]
pub const PROTOCOL_VERSION_1: u8 = 0x00;
/// The protocol code of version 2.0 at an audio interface and in an interface association (version 2.0 section
/// 4.1: Internet Protocol version 2.0).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "IP_VERSION_02_00")]
#[doc(alias = "UAC_VERSION_2")]
pub const PROTOCOL_VERSION_2: u8 = 0x20;

/// `bDescriptorType` of a class-specific interface descriptor (version 1.0 table A-4, version 2.0 table 4-1).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CS_INTERFACE")]
pub const CLASS_SPECIFIC_INTERFACE_DESCRIPTOR_TYPE: u8 = 0x24;
/// `bDescriptorType` of a class-specific endpoint descriptor (version 1.0 table A-4, version 2.0 table 4-1).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CS_ENDPOINT")]
pub const CLASS_SPECIFIC_ENDPOINT_DESCRIPTOR_TYPE: u8 = 0x25;

/// The control header's `bDescriptorSubtype` (version 1.0 table A-5, version 2.0 table 4-2).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "HEADER")]
#[doc(alias = "AC_HEADER")]
pub const AUDIO_CONTROL_HEADER: u8 = 0x01;
/// A terminal's `bDescriptorSubtype` for an input terminal.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const INPUT_TERMINAL: u8 = 0x02;
/// A terminal's `bDescriptorSubtype` for an output terminal.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const OUTPUT_TERMINAL: u8 = 0x03;
/// A unit's `bDescriptorSubtype` for a mixer unit.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const MIXER_UNIT: u8 = 0x04;
/// A unit's `bDescriptorSubtype` for a selector unit.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const SELECTOR_UNIT: u8 = 0x05;
/// A unit's `bDescriptorSubtype` for a feature unit.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const FEATURE_UNIT: u8 = 0x06;
/// A unit's `bDescriptorSubtype` for a processing unit.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const PROCESSING_UNIT: u8 = 0x07;
/// A unit's `bDescriptorSubtype` for an extension unit.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const EXTENSION_UNIT: u8 = 0x08;
/// A clock entity's `bDescriptorSubtype` for a clock source (version 2.0 table 4-2).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const CLOCK_SOURCE: u8 = 0x0a;
/// A clock entity's `bDescriptorSubtype` for a clock selector (version 2.0 table 4-2).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const CLOCK_SELECTOR: u8 = 0x0b;
/// A clock entity's `bDescriptorSubtype` for a clock multiplier (version 2.0 table 4-2).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const CLOCK_MULTIPLIER: u8 = 0x0c;
/// A unit's `bDescriptorSubtype` for a sample rate converter (version 2.0 table 4-2).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const SAMPLE_RATE_CONVERTER: u8 = 0x0d;

/// The streaming interface's `bDescriptorSubtype` for its general descriptor.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "AS_GENERAL")]
pub const AUDIO_STREAMING_GENERAL: u8 = 0x01;
/// The streaming interface's `bDescriptorSubtype` for a format type descriptor.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const FORMAT_TYPE: u8 = 0x02;
/// The class-specific endpoint's `bDescriptorSubtype` for the general endpoint descriptor.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "EP_GENERAL")]
pub const ENDPOINT_GENERAL: u8 = 0x01;

/// The format type code of a Type I format (version 1.0 section 3.7.2.2, version 2.0 section 2.3.1.6.1).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const FORMAT_TYPE_I: u8 = 0x01;

/// The `bRequest` that sets the current value of a control (version 1.0 section 5.2.1, version 2.0
/// section 5.2.1).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "SET_CUR")]
pub const SET_CURRENT: u8 = 0x01;
/// The `bRequest` that reads the current value of a control, version 1.0 only.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "GET_CUR")]
pub const GET_CURRENT: u8 = 0x81;
/// The version 2.0 `bRequest` that both sets and reads the current value of a control (table
/// A-14); `bmRequestType` gives the direction. It is the same code as [`SET_CURRENT`].
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "CUR")]
pub const CURRENT: u8 = 0x01;
/// `bRequest` `RANGE` of version 2.0 (table A-14), which reads a control's minimum, maximum and
/// resolution in one reply. Version 2.0 has no `GET_MIN`, `GET_MAX` or `GET_RES`.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const RANGE: u8 = 0x02;
/// The version 2.0 `bRequest` that writes and reads a control's memory space (table A-14);
/// `bmRequestType` gives the direction, so the code carries no direction bit of its own.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "MEM")]
pub const MEMORY: u8 = 0x03;
/// The `bRequest` that sets the minimum of a control, version 1.0 only.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "SET_MIN")]
pub const SET_MINIMUM: u8 = 0x02;
/// The `bRequest` that reads the minimum of a control, version 1.0 only.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "GET_MIN")]
pub const GET_MINIMUM: u8 = 0x82;
/// The `bRequest` that sets the maximum of a control, version 1.0 only.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "SET_MAX")]
pub const SET_MAXIMUM: u8 = 0x03;
/// The `bRequest` that reads the maximum of a control, version 1.0 only.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "GET_MAX")]
pub const GET_MAXIMUM: u8 = 0x83;
/// The `bRequest` that sets the resolution of a control, version 1.0 only.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "SET_RES")]
pub const SET_RESOLUTION: u8 = 0x04;
/// The `bRequest` that reads the resolution of a control, version 1.0 only.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "GET_RES")]
pub const GET_RESOLUTION: u8 = 0x84;
/// The `bRequest` that writes to a control's memory space, version 1.0 only: `bmRequestType` bit 7
/// is zero, the host-to-device direction.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "SET_MEM")]
pub const SET_MEMORY: u8 = 0x05;
/// The `bRequest` that reads a control's memory space, version 1.0 only: `bmRequestType` bit 7 is
/// one, the device-to-host direction.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "GET_MEM")]
pub const GET_MEMORY: u8 = 0x85;

/// The control selector `MUTE_CONTROL` of a feature unit (version 1.0 table 5-2, version 2.0 table 5-2).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const MUTE_CONTROL: u16 = 0x01;
/// The control selector `VOLUME_CONTROL` of a feature unit.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const VOLUME_CONTROL: u16 = 0x02;
/// The control selector `SAMPLING_FREQ_CONTROL`: at an endpoint in version 1.0 (table 5-2) and at a
/// clock source in version 2.0 (table 5-3).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "SAMPLING_FREQ_CONTROL")]
pub const SAMPLING_FREQUENCY_CONTROL: u16 = 0x01;

/// How many bytes a version 1.0 sampling frequency carries: a 24-bit value (version 1.0 section 5.2.3.1).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const VERSION_1_SAMPLING_FREQUENCY_BYTES: usize = 3;
/// How many bytes a version 2.0 sampling frequency carries: a 32-bit value (version 2.0 section 5.2.3.1).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const VERSION_2_SAMPLING_FREQUENCY_BYTES: usize = 4;

/// The highest sampling frequency that version 1.0's three bytes can carry (0xFFFFFF Hz).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "MAXIMUM_UAC1_SAMPLING_FREQUENCY")]
pub const MAXIMUM_VERSION_1_SAMPLING_FREQUENCY_HERTZ: u32 = 0x00ff_ffff;

/// How many control descriptors an [`AudioFunction`] holds.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const MAXIMUM_CONTROL_DESCRIPTORS: usize = 24;
/// How many streaming alternate settings an [`AudioFunction`] holds.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const MAXIMUM_STREAMING_ALTERNATES: usize = 8;
/// How many formats one streaming alternate setting holds.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const MAXIMUM_FORMATS: usize = 4;
/// How many isochronous endpoints one streaming alternate setting holds.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const MAXIMUM_ENDPOINTS: usize = 2;

/// **Which version of the audio class a function speaks**, from its interface protocol code.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AudioVersion {
    /// version 1.0, protocol 0.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "UAC_VERSION_1")]
    One,
    /// version 2.0, protocol 0x20.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "UAC_VERSION_2")]
    Two,
}

impl AudioVersion {
    /// The interface protocol code this version uses.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::audio::AudioVersion;
    ///
    /// assert_eq!(AudioVersion::One.protocol(), 0);
    /// assert_eq!(AudioVersion::Two.protocol(), 0x20);
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn protocol(self) -> u8 {
        match self {
            Self::One => PROTOCOL_VERSION_1,
            Self::Two => PROTOCOL_VERSION_2,
        }
    }

    /// The version of `protocol`, or `None` for a code neither specification gives an audio
    /// interface.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::audio::AudioVersion;
    ///
    /// assert_eq!(AudioVersion::from_protocol(0x20), Some(AudioVersion::Two));
    /// assert_eq!(AudioVersion::from_protocol(0x01), None);
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn from_protocol(protocol: u8) -> Option<AudioVersion> {
        match protocol {
            PROTOCOL_VERSION_1 => Some(Self::One),
            PROTOCOL_VERSION_2 => Some(Self::Two),
            _ => None,
        }
    }

    /// How many bytes a sampling frequency carries in this version.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn sampling_frequency_size_bytes(self) -> usize {
        match self {
            Self::One => VERSION_1_SAMPLING_FREQUENCY_BYTES,
            Self::Two => VERSION_2_SAMPLING_FREQUENCY_BYTES,
        }
    }
}

/// **Why no audio function was found.** Each names the fact a person at the bench needs.
///
/// A later release may add a refusal, or a field to one, so a `match` on it ends in a wildcard arm
/// and a pattern on a variant's fields ends in `..`.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum AudioFunctionError {
    /// The configuration itself was refused, or a class descriptor it held was malformed.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Descriptor(DescriptorError),
    /// The configuration has no audio control interface of class 1, subclass 1 at alternate
    /// setting 0 with an audio protocol (0 or 0x20).
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    NoAudioFunction,
    /// An audio control interface with no class-specific header descriptor.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    NoControlHeader {
        /// The control interface.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        interface: u8,
    },
    /// An audio function with more descriptors of a kind than this module holds. The bounds are
    /// [`MAXIMUM_CONTROL_DESCRIPTORS`], [`MAXIMUM_STREAMING_ALTERNATES`], [`MAXIMUM_FORMATS`] and
    /// [`MAXIMUM_ENDPOINTS`].
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    TooManyDescriptors,
}

impl From<DescriptorError> for AudioFunctionError {
    fn from(refusal: DescriptorError) -> AudioFunctionError {
        AudioFunctionError::Descriptor(refusal)
    }
}

impl core::fmt::Display for AudioFunctionError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Descriptor(refusal) => refusal.fmt(f),
            Self::NoAudioFunction => f.write_str("no audio function in the configuration"),
            Self::NoControlHeader { interface } => {
                write!(
                    f,
                    "audio control interface {interface} has no header descriptor"
                )
            }
            Self::TooManyDescriptors => f.write_str("more audio descriptors than the module holds"),
        }
    }
}

impl core::error::Error for AudioFunctionError {}

/// **An isochronous endpoint of a streaming alternate setting**, with its class-specific
/// descriptor when the device sent one.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IsochronousEndpoint {
    number_and_direction: u8,
    attributes: u8,
    maximum_packet_size_bytes: u16,
    interval: u8,
    descriptor: Option<StreamingEndpointDescriptor>,
}

impl IsochronousEndpoint {
    /// `bEndpointAddress`: the endpoint number in bits 3:0 and the direction in bit 7.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "bEndpointAddress")]
    #[must_use]
    pub const fn number_and_direction(&self) -> u8 {
        self.number_and_direction
    }

    /// The endpoint number, 1 to 15.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn number(&self) -> u8 {
        self.number_and_direction & 0x0f
    }

    /// Which way the endpoint's audio flows.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn direction(&self) -> Direction {
        if self.number_and_direction & 0x80 != 0 {
            Direction::DeviceToHost
        } else {
            Direction::HostToDevice
        }
    }

    /// `bmAttributes`: the transfer type in bits 1:0, the synchronization type in bits 3:2 and the
    /// usage type in bits 5:4.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "bmAttributes")]
    #[must_use]
    pub const fn attributes(&self) -> u8 {
        self.attributes
    }

    /// The packet size in bytes, bits 10:0 of `wMaxPacketSize`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "wMaxPacketSize")]
    #[must_use]
    pub const fn maximum_packet_size_bytes(&self) -> u16 {
        self.maximum_packet_size_bytes
    }

    /// `bInterval`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn interval(&self) -> u8 {
        self.interval
    }

    /// The synchronization type in bits 3:2: 0 none, 1 asynchronous, 2 adaptive, 3 synchronous.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn synchronization_type(&self) -> u8 {
        (self.attributes >> 2) & 0x3
    }

    /// The usage type in bits 5:4: 0 data, 1 feedback, 2 implicit feedback.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn usage_type(&self) -> u8 {
        (self.attributes >> 4) & 0x3
    }

    /// The class-specific endpoint descriptor, when the device sent one.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn descriptor(&self) -> Option<StreamingEndpointDescriptor> {
        self.descriptor
    }
}

/// **One streaming alternate setting**: the interface and setting to select, the stream's general
/// descriptor, its formats and its isochronous endpoints.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamingAlternate<'a> {
    interface: u8,
    alternate_setting: u8,
    general: Option<StreamingGeneral>,
    formats: [Option<AudioFormat<'a>>; MAXIMUM_FORMATS],
    endpoints: [Option<IsochronousEndpoint>; MAXIMUM_ENDPOINTS],
}

impl<'a> StreamingAlternate<'a> {
    /// `bInterfaceNumber`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn interface(&self) -> u8 {
        self.interface
    }

    /// `bAlternateSetting`: the argument to `SET_INTERFACE`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "bAlternateSetting")]
    #[must_use]
    pub const fn alternate_setting(&self) -> u8 {
        self.alternate_setting
    }

    /// The stream's general descriptor.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn general_descriptor(&self) -> Option<StreamingGeneral> {
        self.general
    }

    /// The terminal the stream carries audio for, from the general descriptor.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn terminal_link(&self) -> Option<u8> {
        match self.general {
            Some(general) => Some(general.terminal_link()),
            None => None,
        }
    }

    /// `bNrChannels`: from the format in version 1.0 and the general descriptor in version 2.0.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub fn channels(&self) -> Option<u8> {
        match self.general {
            Some(general) => match general.channels() {
                Some(channels) => Some(channels),
                None => self
                    .formats
                    .iter()
                    .flatten()
                    .find_map(AudioFormat::channels),
            },
            None => self
                .formats
                .iter()
                .flatten()
                .find_map(AudioFormat::channels),
        }
    }

    /// `bmChannelConfig`, in version 2.0.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn channel_configuration(&self) -> Option<u32> {
        match self.general {
            Some(general) => general.channel_configuration(),
            None => None,
        }
    }

    /// The formats this alternate setting offers.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn formats(&self) -> impl Iterator<Item = &AudioFormat<'a>> + '_ {
        self.formats.iter().flatten()
    }

    /// The isochronous endpoints of this alternate setting.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn endpoints(&self) -> impl Iterator<Item = &IsochronousEndpoint> + '_ {
        self.endpoints.iter().flatten()
    }

    /// The endpoint that carries audio: the first whose synchronization type is not none, or the
    /// only endpoint when there is one.
    ///
    /// The usage type cannot tell them apart: version 1.0 leaves bits 5:4 of `bmAttributes`
    /// reserved, so its synch endpoint reads as usage 0, and an implicit feedback data endpoint
    /// reads as usage 2. A data endpoint always has a synchronization type and a synch or feedback
    /// endpoint never does, which is the rule OpenBSD's `uaudio_process_as_ep` applies to both
    /// versions; it also takes a lone endpoint as data, since many devices leave the type at none.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub fn data_endpoint(&self) -> Option<&IsochronousEndpoint> {
        let mut endpoints = self.endpoints.iter().flatten();
        match (endpoints.next(), endpoints.next()) {
            (Some(only), None) => Some(only),
            _ => self
                .endpoints
                .iter()
                .flatten()
                .find(|endpoint| endpoint.synchronization_type() != 0),
        }
    }

    /// The synch endpoint of version 1.0 or the feedback endpoint of version 2.0, if the device
    /// sent one: an endpoint other than [`Self::data_endpoint`] whose synchronization type is none.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub fn feedback_endpoint(&self) -> Option<&IsochronousEndpoint> {
        let data = self
            .data_endpoint()
            .map(IsochronousEndpoint::number_and_direction);
        self.endpoints.iter().flatten().find(|endpoint| {
            endpoint.synchronization_type() == 0 && Some(endpoint.number_and_direction()) != data
        })
    }
}

/// **One class-specific control descriptor**, as [`AudioFunction`] holds it.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum AudioControlDescriptor<'a> {
    /// The control header.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Header(AudioControlHeader<'a>),
    /// An input or output terminal.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Terminal(Terminal),
    /// A feature unit.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    FeatureUnit(FeatureUnit<'a>),
    /// A mixer unit.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    MixerUnit(MixerUnit<'a>),
    /// A selector unit.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    SelectorUnit(SelectorUnit<'a>),
    /// A clock source, in version 2.0.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    ClockSource(ClockSource),
    /// A clock selector, in version 2.0.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    ClockSelector(ClockSelector<'a>),
    /// A unit this module does not read in full.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    OtherUnit(OtherUnit),
}

/// **An audio function**: its control interface, its topology and its streams. Only
/// [`find_audio_function`] builds one, so every value describes interfaces a device sent, and its
/// fields are private, each read through a method named for it.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioFunction<'a> {
    configuration: u8,
    version: AudioVersion,
    control_interface: u8,
    controls: [Option<AudioControlDescriptor<'a>>; MAXIMUM_CONTROL_DESCRIPTORS],
    streams: [Option<StreamingAlternate<'a>>; MAXIMUM_STREAMING_ALTERNATES],
}

impl<'a> AudioFunction<'a> {
    /// The `bConfigurationValue` to select with `SET_CONFIGURATION`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn configuration_value(&self) -> u8 {
        self.configuration
    }

    /// Which version of the audio class the function speaks.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn version(&self) -> AudioVersion {
        self.version
    }

    /// The audio control interface's number: the interface the control descriptors live under,
    /// and the low byte of `wIndex` in a request to one of its entities.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn control_interface(&self) -> u8 {
        self.control_interface
    }

    /// Entity `id` of this function's control interface, to address a request to a unit, a
    /// terminal or a clock.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn entity(&self, id: u8) -> Entity {
        Entity::new(self.control_interface, id)
    }

    /// Every class-specific control descriptor, in the order the device sent them.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn control_descriptors(&self) -> impl Iterator<Item = &AudioControlDescriptor<'a>> + '_ {
        self.controls.iter().flatten()
    }

    /// The control header, when the function has one.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub fn header(&self) -> Option<&AudioControlHeader<'a>> {
        self.control_descriptors()
            .find_map(|descriptor| match descriptor {
                AudioControlDescriptor::Header(header) => Some(header),
                _ => None,
            })
    }

    /// The terminals, input and output, in the order the device sent them.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn terminals(&self) -> impl Iterator<Item = &Terminal> + '_ {
        self.control_descriptors()
            .filter_map(|descriptor| match descriptor {
                AudioControlDescriptor::Terminal(terminal) => Some(terminal),
                _ => None,
            })
    }

    /// The units: every control descriptor that is neither a header nor a terminal.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn units(&self) -> impl Iterator<Item = &AudioControlDescriptor<'a>> + '_ {
        self.control_descriptors().filter(|descriptor| {
            !matches!(
                descriptor,
                AudioControlDescriptor::Header(_) | AudioControlDescriptor::Terminal(_)
            )
        })
    }

    /// The feature units, whose mute and volume requests the module builds.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn feature_units(&self) -> impl Iterator<Item = &FeatureUnit<'a>> + '_ {
        self.control_descriptors()
            .filter_map(|descriptor| match descriptor {
                AudioControlDescriptor::FeatureUnit(unit) => Some(unit),
                _ => None,
            })
    }

    /// The clock sources, in version 2.0.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn clock_sources(&self) -> impl Iterator<Item = &ClockSource> + '_ {
        self.control_descriptors()
            .filter_map(|descriptor| match descriptor {
                AudioControlDescriptor::ClockSource(clock) => Some(clock),
                _ => None,
            })
    }

    /// The clock selectors, in version 2.0.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn clock_selectors(&self) -> impl Iterator<Item = &ClockSelector<'a>> + '_ {
        self.control_descriptors()
            .filter_map(|descriptor| match descriptor {
                AudioControlDescriptor::ClockSelector(clock) => Some(clock),
                _ => None,
            })
    }

    /// The streaming alternate settings, in the order the device sent them.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn streams(&self) -> impl Iterator<Item = &StreamingAlternate<'a>> + '_ {
        self.streams.iter().flatten()
    }
}

/// Whether an interface number belongs to the function's association.
fn is_in_association(number: u8, association: Option<(u8, u8)>, collections: &[u8]) -> bool {
    if let Some((first, count)) = association {
        if count != 0 {
            return number >= first && u16::from(number) < u16::from(first) + u16::from(count);
        }
    }
    if !collections.is_empty() {
        return collections.contains(&number);
    }
    true
}

/// **Find an audio function in a configuration**: its control interface and the streaming
/// alternate settings that belong to it, with the terminals, units and formats between them.
/// A function is matched by the first interface association descriptor (IAD) of class 1, or, for
/// a device that sends none, by its audio control interface, of class 1, subclass 1 and protocol
/// 0 or 0x20 at alternate setting 0, and the streaming interfaces its version 1.0 header collects.
/// Without either bound, every later streaming interface of the same version belongs to it.
/// A streaming interface is one of class 1, subclass 2 and the control interface's protocol. Every
/// alternate setting above 0 with an isochronous endpoint is returned, with the formats and
/// class-specific endpoint descriptors the device sent. Setting 0 carries no bandwidth.
/// # Errors
/// [`AudioFunctionError::Descriptor`] for a refused configuration or a malformed class descriptor;
/// [`AudioFunctionError::NoAudioFunction`] for no control interface;
/// [`AudioFunctionError::NoControlHeader`] for a control interface with no header; and
/// [`AudioFunctionError::TooManyDescriptors`] beyond the module's bounds.
/// # Examples
/// A microphone and its stream, cut to what matters:
/// ```
/// use universal_serial_bus_host::audio::{AudioVersion, AudioFunctionError, find_audio_function};
/// # fn main() -> Result<(), AudioFunctionError> {
/// let configuration = [
///     9, 2, 91, 0, 2, 1, 0, 0x80, 50, // configuration, 91 bytes, two interfaces
///     9, 4, 0, 0, 0, 1, 1, 0, 0, // interface 0: audio control
///     9, 0x24, 1, 0, 1, 0x3b, 0, 1, 1, // header, collecting interface 1
///     12, 0x24, 2, 5, 1, 2, 0, 2, 3, 0, 0, 0, // input terminal 5: microphone
///     9, 0x24, 3, 8, 1, 3, 0, 5, 0, // output terminal 8: speaker, from terminal 5
///     9, 4, 1, 0, 0, 1, 2, 0, 0, // interface 1: streaming, setting 0
///     9, 4, 1, 1, 1, 1, 2, 0, 0, // interface 1: streaming, setting 1
///     7, 0x24, 1, 8, 1, 1, 0, // the stream carries output terminal 8
///     11, 0x24, 2, 1, 2, 2, 16, 1, 0x44, 0xac, 0, // Type I, 2 channels, 44100 Hz
///     7, 5, 0x81, 5, 0xe4, 0, 4, // endpoint 1 IN, isochronous, 228 bytes
/// ];
/// let function = find_audio_function(&configuration)?;
/// let stream = function.streams().next().unwrap();
/// assert_eq!((stream.interface(), stream.alternate_setting(), stream.channels()), (1, 1, Some(2)));
/// # Ok(())
/// # }
/// ```
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub fn find_audio_function<'a>(
    configuration: &'a [u8],
) -> Result<AudioFunction<'a>, AudioFunctionError> {
    let walk = ConfigurationWalk::new(configuration)?;
    let mut finder = Finder::new(walk.header().configuration_value());
    for descriptor in walk {
        finder.step(descriptor?)?;
    }
    finder.finish()
}

/// What one class-specific control descriptor turned out to be.
enum ControlRead<'a> {
    /// The header, with the interfaces it collects.
    Header {
        collections: &'a [u8],
        descriptor: AudioControlDescriptor<'a>,
    },
    /// A descriptor the function keeps.
    Descriptor(AudioControlDescriptor<'a>),
    /// A subtype the module does not read here.
    Ignored,
}

/// Read one class-specific control descriptor of `version`.
fn read_control<'a>(
    bytes: &'a [u8],
    version: AudioVersion,
) -> Result<ControlRead<'a>, AudioFunctionError> {
    let descriptor = match bytes[2] {
        AUDIO_CONTROL_HEADER => {
            let header = AudioControlHeader::parse(bytes, version)?;
            return Ok(ControlRead::Header {
                collections: header.streaming_interface_numbers(),
                descriptor: AudioControlDescriptor::Header(header),
            });
        }
        INPUT_TERMINAL => {
            let terminal = InputTerminal::parse(bytes, version)?;
            AudioControlDescriptor::Terminal(Terminal {
                id: terminal.id(),
                kind: TerminalKind::Input,
                terminal_type: terminal.terminal_type(),
                associated_terminal: terminal.associated_terminal(),
                channels: Some(terminal.channels()),
                channel_configuration: Some(terminal.channel_configuration()),
                source: None,
                clock_source: terminal.clock_source(),
                controls: terminal.controls(),
            })
        }
        OUTPUT_TERMINAL => {
            let terminal = OutputTerminal::parse(bytes, version)?;
            AudioControlDescriptor::Terminal(Terminal {
                id: terminal.id(),
                kind: TerminalKind::Output,
                terminal_type: terminal.terminal_type(),
                associated_terminal: terminal.associated_terminal(),
                channels: None,
                channel_configuration: None,
                source: Some(terminal.source()),
                clock_source: terminal.clock_source(),
                controls: terminal.controls(),
            })
        }
        FEATURE_UNIT => AudioControlDescriptor::FeatureUnit(FeatureUnit::parse(bytes, version)?),
        MIXER_UNIT => AudioControlDescriptor::MixerUnit(MixerUnit::parse(bytes, version)?),
        SELECTOR_UNIT => AudioControlDescriptor::SelectorUnit(SelectorUnit::parse(bytes, version)?),
        CLOCK_SOURCE => AudioControlDescriptor::ClockSource(ClockSource::parse(bytes)?),
        CLOCK_SELECTOR => AudioControlDescriptor::ClockSelector(ClockSelector::parse(bytes)?),
        PROCESSING_UNIT | EXTENSION_UNIT | CLOCK_MULTIPLIER | SAMPLE_RATE_CONVERTER => {
            AudioControlDescriptor::OtherUnit(OtherUnit::parse(bytes)?)
        }
        _ => return Ok(ControlRead::Ignored),
    };
    Ok(ControlRead::Descriptor(descriptor))
}

/// Read one class-specific streaming descriptor into `stream`.
fn read_stream<'a>(
    stream: &mut StreamingBuilder<'a>,
    bytes: &'a [u8],
    version: AudioVersion,
) -> Result<(), AudioFunctionError> {
    if bytes[1] == CLASS_SPECIFIC_INTERFACE_DESCRIPTOR_TYPE {
        match bytes[2] {
            AUDIO_STREAMING_GENERAL => {
                stream.general = Some(StreamingGeneral::parse(bytes, version)?);
            }
            // A format other than Type I (PCM) is skipped, not refused, as OpenBSD's
            // uaudio_process_as_format skips it: one compressed alternate setting must not hide
            // the function's PCM ones.
            FORMAT_TYPE if bytes.get(3).is_some_and(|&kind| kind != FORMAT_TYPE_I) => {
                stream.other_format = true;
            }
            FORMAT_TYPE => {
                stream.formats.store(AudioFormat::parse(bytes, version)?)?;
            }
            _ => {}
        }
    } else if bytes[1] == CLASS_SPECIFIC_ENDPOINT_DESCRIPTOR_TYPE {
        let descriptor = StreamingEndpointDescriptor::parse(bytes, version)?;
        if let Some(endpoint) = stream.endpoints.last_mut() {
            endpoint.descriptor = Some(descriptor);
        }
    }
    Ok(())
}

/// The state of one walk over a configuration, and the function it is building.
struct Finder<'a> {
    configuration: u8,
    association: Option<(u8, u8, u8)>,
    control: Option<InterfaceDescriptor>,
    version: Option<AudioVersion>,
    collections: &'a [u8],
    function: Option<AudioFunction<'a>>,
    inside_control: bool,
    stream: Option<StreamingBuilder<'a>>,
    saw_header: bool,
}

impl<'a> Finder<'a> {
    fn new(configuration: u8) -> Self {
        Self {
            configuration,
            association: None,
            control: None,
            version: None,
            collections: &[],
            function: None,
            inside_control: false,
            stream: None,
            saw_header: false,
        }
    }

    fn step(&mut self, descriptor: WalkedDescriptor<'a>) -> Result<(), AudioFunctionError> {
        match descriptor {
            WalkedDescriptor::Interface(interface) => self.interface(interface),
            WalkedDescriptor::Other(bytes) => self.other(bytes),
            WalkedDescriptor::Endpoint {
                endpoint_descriptor,
                ..
            } => self.endpoint(&endpoint_descriptor),
            WalkedDescriptor::InterfaceAssociation(association) => {
                self.association(&association);
                Ok(())
            }
            // A companion adds burst and stream limits to its endpoint, which an audio stream does
            // not read.
            WalkedDescriptor::EndpointCompanion { .. } => Ok(()),
        }
    }

    fn association(&mut self, association: &InterfaceAssociationDescriptor) {
        if association.class() == CLASS_AUDIO && self.association.is_none() {
            self.association = Some((
                association.first_interface(),
                association.interfaces(),
                association.protocol(),
            ));
        }
    }

    fn interface(&mut self, interface: InterfaceDescriptor) -> Result<(), AudioFunctionError> {
        if let Some(builder) = self.stream.take() {
            if let Some(function) = &mut self.function {
                function.store_stream(builder)?;
            }
        }
        self.inside_control = interface.number()
            == self.control.map_or(u8::MAX, |control| control.number())
            && interface.alternate_setting() == 0;
        if interface.class() == CLASS_AUDIO
            && interface.subclass() == SUBCLASS_AUDIO_CONTROL
            && interface.alternate_setting() == 0
            && self.control.is_none()
        {
            let found = AudioVersion::from_protocol(interface.protocol()).or_else(|| {
                self.association
                    .and_then(|(_, _, protocol)| AudioVersion::from_protocol(protocol))
            });
            if let Some(found) = found {
                self.control = Some(interface);
                self.version = Some(found);
                self.function = Some(AudioFunction {
                    configuration: self.configuration,
                    version: found,
                    control_interface: interface.number(),
                    controls: [None; MAXIMUM_CONTROL_DESCRIPTORS],
                    streams: [None; MAXIMUM_STREAMING_ALTERNATES],
                });
                self.inside_control = true;
            }
        }
        if let Some(found) = self.version.filter(|_| self.function.is_some()) {
            let is_stream = interface.class() == CLASS_AUDIO
                && interface.subclass() == SUBCLASS_AUDIO_STREAMING
                && interface.alternate_setting() != 0
                && AudioVersion::from_protocol(interface.protocol()) == Some(found)
                && is_in_association(
                    interface.number(),
                    self.association.map(|(first, count, _)| (first, count)),
                    self.collections,
                );
            if is_stream {
                self.stream = Some(StreamingBuilder::new(
                    interface.number(),
                    interface.alternate_setting(),
                ));
            }
        }
        Ok(())
    }

    fn other(&mut self, bytes: &'a [u8]) -> Result<(), AudioFunctionError> {
        let Some(version) = self.version else {
            return Ok(());
        };
        if self.inside_control
            && bytes[1] == CLASS_SPECIFIC_INTERFACE_DESCRIPTOR_TYPE
            && bytes.len() >= 3
        {
            let Some(function) = &mut self.function else {
                return Ok(());
            };
            match read_control(bytes, version)? {
                ControlRead::Header {
                    collections,
                    descriptor,
                } => {
                    self.saw_header = true;
                    self.collections = collections;
                    function.store_control(descriptor)?;
                }
                ControlRead::Descriptor(descriptor) => function.store_control(descriptor)?,
                ControlRead::Ignored => {}
            }
        } else if let Some(stream) = &mut self.stream {
            if bytes.len() >= 3 {
                read_stream(stream, bytes, version)?;
            }
        }
        Ok(())
    }

    fn endpoint(&mut self, endpoint: &EndpointDescriptor) -> Result<(), AudioFunctionError> {
        if let Some(stream) = &mut self.stream {
            if endpoint.transfer_type() == TransferType::Isochronous
                && endpoint.number() != 0
                && endpoint.maximum_packet_size_bytes() != 0
            {
                stream.endpoints.store(IsochronousEndpoint {
                    number_and_direction: endpoint.number_and_direction(),
                    attributes: endpoint.attributes(),
                    maximum_packet_size_bytes: endpoint.maximum_packet_size_bytes(),
                    interval: endpoint.interval(),
                    descriptor: None,
                })?;
            }
        }
        Ok(())
    }

    fn finish(mut self) -> Result<AudioFunction<'a>, AudioFunctionError> {
        if let Some(builder) = self.stream.take() {
            if let Some(function) = &mut self.function {
                function.store_stream(builder)?;
            }
        }
        let function = self.function.ok_or(AudioFunctionError::NoAudioFunction)?;
        if !self.saw_header {
            return Err(AudioFunctionError::NoControlHeader {
                interface: self.control.map_or(0, |control| control.number()),
            });
        }
        Ok(function)
    }
}

/// A fixed array of `Option<T>` that remembers its first empty slot.
#[derive(Debug, Clone, Copy)]
struct Slots<T, const N: usize> {
    values: [Option<T>; N],
}

impl<T: Copy, const N: usize> Slots<T, N> {
    const fn new() -> Self {
        Self { values: [None; N] }
    }

    fn store(&mut self, value: T) -> Result<(), AudioFunctionError> {
        match self.values.iter_mut().find(|slot| slot.is_none()) {
            Some(slot) => {
                *slot = Some(value);
                Ok(())
            }
            None => Err(AudioFunctionError::TooManyDescriptors),
        }
    }

    /// The slot holding the last value stored, for the class-specific endpoint descriptor that
    /// follows its endpoint.
    fn last_mut(&mut self) -> Option<&mut T> {
        self.values.iter_mut().rev().flatten().next()
    }
}

/// A streaming alternate setting while the walk is inside it.
struct StreamingBuilder<'a> {
    interface: u8,
    alternate_setting: u8,
    general: Option<StreamingGeneral>,
    formats: Slots<AudioFormat<'a>, MAXIMUM_FORMATS>,
    endpoints: Slots<IsochronousEndpoint, MAXIMUM_ENDPOINTS>,
    /// Whether the alternate setting carried a format other than Type I.
    other_format: bool,
}

impl<'a> StreamingBuilder<'a> {
    fn new(interface: u8, alternate_setting: u8) -> Self {
        Self {
            interface,
            alternate_setting,
            general: None,
            formats: Slots::new(),
            endpoints: Slots::new(),
            other_format: false,
        }
    }

    /// The alternate setting, unless it has no isochronous endpoint or offers only formats other
    /// than Type I.
    fn finish(self) -> Option<StreamingAlternate<'a>> {
        let no_type_one = self.formats.values.iter().all(Option::is_none);
        if self.endpoints.values.iter().all(Option::is_none) || (self.other_format && no_type_one) {
            return None;
        }
        Some(StreamingAlternate {
            interface: self.interface,
            alternate_setting: self.alternate_setting,
            general: self.general,
            formats: self.formats.values,
            endpoints: self.endpoints.values,
        })
    }
}

impl<'a> AudioFunction<'a> {
    fn store_control(
        &mut self,
        descriptor: AudioControlDescriptor<'a>,
    ) -> Result<(), AudioFunctionError> {
        match self.controls.iter_mut().find(|slot| slot.is_none()) {
            Some(slot) => {
                *slot = Some(descriptor);
                Ok(())
            }
            None => Err(AudioFunctionError::TooManyDescriptors),
        }
    }

    fn store_stream(&mut self, builder: StreamingBuilder<'a>) -> Result<(), AudioFunctionError> {
        let Some(stream) = builder.finish() else {
            return Ok(());
        };
        match self.streams.iter_mut().find(|slot| slot.is_none()) {
            Some(slot) => {
                *slot = Some(stream);
                Ok(())
            }
            None => Err(AudioFunctionError::TooManyDescriptors),
        }
    }
}

/// **A sampling frequency**, in Hz.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SamplingFrequency(u32);

impl SamplingFrequency {
    /// The frequency `hertz`.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::audio::SamplingFrequency;
    ///
    /// assert_eq!(SamplingFrequency::new(48_000).hertz(), 48_000);
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn new(hertz: u32) -> Self {
        Self(hertz)
    }

    /// The frequency in Hz.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn hertz(self) -> u32 {
        self.0
    }

    /// The three bytes a version 1.0 sampling frequency carries, or `None` above
    /// [`MAXIMUM_VERSION_1_SAMPLING_FREQUENCY_HERTZ`].
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::audio::SamplingFrequency;
    ///
    /// assert_eq!(SamplingFrequency::new(44_100).to_version_1_bytes(), Some([0x44, 0xac, 0]));
    /// assert_eq!(SamplingFrequency::new(1 << 24).to_version_1_bytes(), None);
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    #[doc(alias = "uac1_bytes")]
    pub const fn to_version_1_bytes(self) -> Option<[u8; VERSION_1_SAMPLING_FREQUENCY_BYTES]> {
        if self.0 > MAXIMUM_VERSION_1_SAMPLING_FREQUENCY_HERTZ {
            return None;
        }
        let bytes = self.0.to_le_bytes();
        Some([bytes[0], bytes[1], bytes[2]])
    }

    /// The four bytes a version 2.0 sampling frequency carries.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::audio::SamplingFrequency;
    ///
    /// assert_eq!(SamplingFrequency::new(48_000).to_version_2_bytes(), [0x80, 0xbb, 0, 0]);
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    #[doc(alias = "uac2_bytes")]
    pub const fn to_version_2_bytes(self) -> [u8; VERSION_2_SAMPLING_FREQUENCY_BYTES] {
        self.0.to_le_bytes()
    }
}

/// **A volume value**, as the feature unit carries it: a signed 16-bit number in units of 1/256 dB
/// from the unit's `GET_MIN` and `GET_MAX` (version 1.0 section 5.2.2.3.3, version 2.0 section 5.2.2.3.3).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Volume(i16);

impl Volume {
    /// The value `raw`.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::audio::Volume;
    ///
    /// assert_eq!(Volume::new(-256).to_le_bytes(), [0, 0xff]);
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn new(raw: i16) -> Self {
        Self(raw)
    }

    /// The value as the class carries it.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn raw(self) -> i16 {
        self.0
    }

    /// The two bytes of a `SET_CUR` data stage.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn to_le_bytes(self) -> [u8; 2] {
        self.0.to_le_bytes()
    }
}

/// The one byte a mute request carries: 1 to mute, 0 to unmute.
///
/// # Examples
///
/// ```
/// use universal_serial_bus_host::audio::mute_value;
///
/// assert_eq!(mute_value(true), 1);
/// assert_eq!(mute_value(false), 0);
/// ```
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[must_use]
pub const fn mute_value(mute: bool) -> u8 {
    mute as u8
}

/// **An entity of an audio function** (a unit, a terminal or a clock), as a class request
/// addresses it: the entity's ID and the number of the audio control interface it lives under.
///
/// A request to an entity carries the ID in the high byte of `wIndex` and the interface in the low
/// byte (version 1.0 section 5.2.1, version 2.0 section 5.2.2), as OpenBSD's `uaudio_req` builds
/// it. [`AudioFunction::entity`] gives one for a function's own control interface.
///
/// # Examples
///
/// ```
/// use universal_serial_bus_host::audio::Entity;
///
/// let unit = Entity::new(0, 7);
/// assert_eq!(unit.request_index(), 0x0700);
/// ```
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Entity {
    /// The audio control interface's number.
    interface: u8,
    /// The entity's ID, unique within that interface.
    id: u8,
}

impl Entity {
    /// Entity `id` of audio control interface `interface`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn new(interface: u8, id: u8) -> Entity {
        Entity { interface, id }
    }

    /// The audio control interface's number.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn interface(self) -> u8 {
        self.interface
    }

    /// The entity's ID (`bUnitID`, `bTerminalID` or `bClockID`).
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn id(self) -> u8 {
        self.id
    }

    /// The `wIndex` of a class request to this entity: the ID in the high byte and the interface
    /// in the low byte.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn request_index(self) -> u16 {
        ((self.id as u16) << 8) | self.interface as u16
    }
}

/// **Where a sampling frequency request goes**, which also fixes the version: an isochronous
/// endpoint in version 1.0, a clock source entity in version 2.0.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SamplingFrequencyTarget {
    /// The endpoint address of a version 1.0 streaming endpoint whose rate is programmable.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Endpoint(u8),
    /// A version 2.0 clock source.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    ClockSource(Entity),
}

impl SamplingFrequencyTarget {
    /// The version of the audio class the target belongs to.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn version(self) -> AudioVersion {
        match self {
            Self::Endpoint(_) => AudioVersion::One,
            Self::ClockSource(_) => AudioVersion::Two,
        }
    }
}

/// The `bRequest` that reads the current value of a control in `version`: `GET_CUR` in version
/// 1.0, `CUR` in version 2.0, whose direction is in `bmRequestType` alone.
const fn read_current(version: AudioVersion) -> u8 {
    match version {
        AudioVersion::One => GET_CURRENT,
        AudioVersion::Two => CURRENT,
    }
}

/// A class request to an interface's entity or to an endpoint.
const fn class_request(
    direction: Direction,
    recipient: Recipient,
    request: u8,
    value: u16,
    index: u16,
    length: u16,
) -> SetupPacket {
    SetupPacket {
        request_type: RequestType::new(direction, RequestKind::Class, recipient),
        request,
        value,
        index,
        length_bytes: length,
    }
}

/// A sampling frequency request to `target`, in either direction.
const fn sampling_frequency_request(
    direction: Direction,
    target: SamplingFrequencyTarget,
) -> SetupPacket {
    let (recipient, index) = match target {
        SamplingFrequencyTarget::Endpoint(address) => (Recipient::Endpoint, address as u16),
        SamplingFrequencyTarget::ClockSource(clock) => {
            (Recipient::Interface, clock.request_index())
        }
    };
    let version = target.version();
    let request = match direction {
        Direction::HostToDevice => SET_CURRENT,
        Direction::DeviceToHost => read_current(version),
    };
    class_request(
        direction,
        recipient,
        request,
        SAMPLING_FREQUENCY_CONTROL << 8,
        index,
        version.sampling_frequency_size_bytes() as u16,
    )
}

/// **Setting the sampling frequency** (the class requests of version 1.0 section 5.2 and version
/// 2.0 section 5.2): `SET_CUR` of three bytes to a version 1.0 endpoint, or `CUR` of four bytes to a
/// version 2.0 clock source. The data stage is [`SamplingFrequency::to_version_1_bytes`] or
/// [`SamplingFrequency::to_version_2_bytes`].
///
/// # Examples
///
/// ```
/// use universal_serial_bus_host::audio::{Entity, SamplingFrequencyTarget, set_sampling_frequency};
///
/// let endpoint = SamplingFrequencyTarget::Endpoint(0x01);
/// assert_eq!(set_sampling_frequency(endpoint).to_le_bytes(), [0x22, 1, 0, 1, 1, 0, 3, 0]);
/// let clock = SamplingFrequencyTarget::ClockSource(Entity::new(0, 0x29));
/// assert_eq!(set_sampling_frequency(clock).to_le_bytes(), [0x21, 1, 0, 1, 0, 0x29, 4, 0]);
/// ```
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[must_use]
pub const fn set_sampling_frequency(target: SamplingFrequencyTarget) -> SetupPacket {
    sampling_frequency_request(Direction::HostToDevice, target)
}

/// **Reading the sampling frequency back**, with the same target and length as
/// [`set_sampling_frequency`]: `GET_CUR` (0x81) in version 1.0, `CUR` (0x01) in version 2.0.
///
/// # Examples
///
/// ```
/// use universal_serial_bus_host::audio::{Entity, SamplingFrequencyTarget, get_sampling_frequency};
///
/// let endpoint = SamplingFrequencyTarget::Endpoint(0x01);
/// assert_eq!(get_sampling_frequency(endpoint).to_le_bytes(), [0xa2, 0x81, 0, 1, 1, 0, 3, 0]);
/// let clock = SamplingFrequencyTarget::ClockSource(Entity::new(0, 0x29));
/// assert_eq!(get_sampling_frequency(clock).to_le_bytes(), [0xa1, 0x01, 0, 1, 0, 0x29, 4, 0]);
/// ```
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[must_use]
pub const fn get_sampling_frequency(target: SamplingFrequencyTarget) -> SetupPacket {
    sampling_frequency_request(Direction::DeviceToHost, target)
}

/// A request for the current value of feature unit control `control` of `unit`'s `channel`.
const fn feature_unit_request(
    direction: Direction,
    version: AudioVersion,
    control: u16,
    unit: Entity,
    channel: u8,
    length: u16,
) -> SetupPacket {
    let request = match direction {
        Direction::HostToDevice => SET_CURRENT,
        Direction::DeviceToHost => read_current(version),
    };
    class_request(
        direction,
        Recipient::Interface,
        request,
        (control << 8) | channel as u16,
        unit.request_index(),
        length,
    )
}

/// **Setting a feature unit's mute** (the feature unit requests of version 1.0 section 5.2 and
/// version 2.0 section 5.2): addressed to `unit` and channel `channel`, where 0 is the master. The one-byte data
/// stage is [`mute_value`].
///
/// # Examples
///
/// ```
/// use universal_serial_bus_host::audio::{AudioVersion, Entity, set_mute};
///
/// let unit = Entity::new(0, 7);
/// assert_eq!(set_mute(AudioVersion::One, unit, 0).to_le_bytes(), [0x21, 1, 0, 1, 0, 7, 1, 0]);
/// ```
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[must_use]
pub const fn set_mute(version: AudioVersion, unit: Entity, channel: u8) -> SetupPacket {
    feature_unit_request(
        Direction::HostToDevice,
        version,
        MUTE_CONTROL,
        unit,
        channel,
        1,
    )
}

/// **Reading a feature unit's mute**: the one byte [`mute_value`] wrote, by `GET_CUR` in version
/// 1.0 and `CUR` in version 2.0.
///
/// # Examples
///
/// ```
/// use universal_serial_bus_host::audio::{AudioVersion, Entity, get_mute};
///
/// let unit = Entity::new(0, 7);
/// assert_eq!(get_mute(AudioVersion::One, unit, 1).to_le_bytes(), [0xa1, 0x81, 1, 1, 0, 7, 1, 0]);
/// assert_eq!(get_mute(AudioVersion::Two, unit, 1).to_le_bytes(), [0xa1, 0x01, 1, 1, 0, 7, 1, 0]);
/// ```
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[must_use]
pub const fn get_mute(version: AudioVersion, unit: Entity, channel: u8) -> SetupPacket {
    feature_unit_request(
        Direction::DeviceToHost,
        version,
        MUTE_CONTROL,
        unit,
        channel,
        1,
    )
}

/// **Setting a feature unit's volume** (the feature unit requests of version 1.0 section 5.2 and
/// version 2.0 section 5.2): addressed to `unit` and channel `channel`. The two-byte data stage is
/// [`Volume::to_le_bytes`].
///
/// # Examples
///
/// ```
/// use universal_serial_bus_host::audio::{AudioVersion, Entity, set_volume};
///
/// let unit = Entity::new(0, 7);
/// assert_eq!(set_volume(AudioVersion::Two, unit, 0).to_le_bytes(), [0x21, 1, 0, 2, 0, 7, 2, 0]);
/// ```
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[must_use]
pub const fn set_volume(version: AudioVersion, unit: Entity, channel: u8) -> SetupPacket {
    feature_unit_request(
        Direction::HostToDevice,
        version,
        VOLUME_CONTROL,
        unit,
        channel,
        2,
    )
}

/// **Reading a feature unit's volume**: the two bytes back, by `GET_CUR` in version 1.0 and `CUR`
/// in version 2.0.
///
/// # Examples
///
/// ```
/// use universal_serial_bus_host::audio::{AudioVersion, Entity, get_volume};
///
/// let unit = Entity::new(0, 7);
/// assert_eq!(get_volume(AudioVersion::One, unit, 2).to_le_bytes(), [0xa1, 0x81, 2, 2, 0, 7, 2, 0]);
/// assert_eq!(get_volume(AudioVersion::Two, unit, 2).to_le_bytes(), [0xa1, 0x01, 2, 2, 0, 7, 2, 0]);
/// ```
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[must_use]
pub const fn get_volume(version: AudioVersion, unit: Entity, channel: u8) -> SetupPacket {
    feature_unit_request(
        Direction::DeviceToHost,
        version,
        VOLUME_CONTROL,
        unit,
        channel,
        2,
    )
}

#[cfg(test)]
mod tests;
#[cfg(kani)]
mod verification;
