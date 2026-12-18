//! The class-specific audio descriptors, and one parser for each.
//!
//! The control interface holds terminals and units; a streaming interface holds a general
//! descriptor, formats and an endpoint descriptor. Each parser reads the fields its specification
//! lays out, refuses another type or subtype and a length that does not hold the descriptor, and
//! never panics. [`crate::audio::find_audio_function`] walks them in the order a device sends them.

use super::{
    AUDIO_CONTROL_HEADER, AUDIO_STREAMING_GENERAL, AudioVersion,
    CLASS_SPECIFIC_ENDPOINT_DESCRIPTOR_TYPE, CLASS_SPECIFIC_INTERFACE_DESCRIPTOR_TYPE,
    CLOCK_SELECTOR, CLOCK_SOURCE, ENDPOINT_GENERAL, FEATURE_UNIT, FORMAT_TYPE, FORMAT_TYPE_I,
    INPUT_TERMINAL, MIXER_UNIT, OUTPUT_TERMINAL, SELECTOR_UNIT,
};
use crate::descriptor::DescriptorError;

/// **A terminal's direction**, from whether its descriptor is an input or an output terminal.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TerminalKind {
    /// An input terminal: audio enters the function here, as from a microphone or the bus.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Input,
    /// An output terminal: audio leaves the function here, as to a speaker or the bus.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Output,
}

/// **A terminal**, read from an [`InputTerminal`] or an [`OutputTerminal`]: an endpoint of the
/// function's topology, with a terminal type and, where the version has one, the clock source that
/// drives it.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Terminal {
    pub(super) id: u8,
    pub(super) kind: TerminalKind,
    pub(super) terminal_type: u16,
    pub(super) associated_terminal: u8,
    pub(super) channels: Option<u8>,
    pub(super) channel_configuration: Option<u32>,
    pub(super) source: Option<u8>,
    pub(super) clock_source: Option<u8>,
    pub(super) controls: Option<u16>,
}

impl Terminal {
    /// `bTerminalID`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn id(&self) -> u8 {
        self.id
    }

    /// Whether the terminal begins or ends the function's audio.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn kind(&self) -> TerminalKind {
        self.kind
    }

    /// `wTerminalType`: 0x0101 for USB streaming, 0x0201 for a microphone, 0x0301 for a speaker,
    /// and the other codes the specifications list.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn terminal_type(&self) -> u16 {
        self.terminal_type
    }

    /// `bAssocTerminal`: the terminal on the other side of a bidirectional association, zero for
    /// none.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn associated_terminal(&self) -> u8 {
        self.associated_terminal
    }

    /// `bNrChannels`, for a terminal that has channels.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn channels(&self) -> Option<u8> {
        self.channels
    }

    /// `wChannelConfig` or `bmChannelConfig`: the speakers the channels map to, for a terminal that
    /// has channels.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn channel_configuration(&self) -> Option<u32> {
        self.channel_configuration
    }

    /// `bSourceID`: the unit or terminal an output terminal reads, for an output terminal.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn source(&self) -> Option<u8> {
        self.source
    }

    /// `bCSourceID`: the clock source that drives the terminal, in version 2.0.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn clock_source(&self) -> Option<u8> {
        self.clock_source
    }

    /// `bmControls`: the controls a version 2.0 input terminal offers, in the bits table 4-7 defines.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn controls(&self) -> Option<u16> {
        self.controls
    }
}

/// **The class-specific audio control header** (version 1.0 section 4.3.2, version 2.0 section 4.3.2): the
/// version, how long the control descriptors are, and, in version 1.0, the streaming interfaces that
/// belong to this function.
///
/// Only [`AudioControlHeader::parse`] builds one, so its fields describe bytes the device sent.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioControlHeader<'a> {
    pub(super) version: AudioVersion,
    pub(super) total_length_bytes: u16,
    pub(super) collections: &'a [u8],
    pub(super) category: Option<u8>,
    pub(super) controls: Option<u8>,
}

impl<'a> AudioControlHeader<'a> {
    /// The audio class version the header speaks.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn version(&self) -> AudioVersion {
        self.version
    }

    /// (`total_length_bytes`, `wTotalLength` in version 1.0 section 4.3.2 and version 2.0 section 4.3.2): the bytes
    /// of the class-specific control descriptors, header included.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "wTotalLength")]
    #[must_use]
    pub const fn total_length_bytes(&self) -> u16 {
        self.total_length_bytes
    }

    /// `baInterfaceNr`: the streaming interfaces that belong to this function, in version 1.0.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "baInterfaceNr")]
    #[must_use]
    pub const fn streaming_interface_numbers(&self) -> &'a [u8] {
        self.collections
    }

    /// `bCategory`: the function's category, in version 2.0.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn category(&self) -> Option<u8> {
        self.category
    }

    /// `bmControls`: the controls of the clock domain or the latency, in version 2.0.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "bmControls")]
    #[must_use]
    pub const fn controls(&self) -> Option<u8> {
        self.controls
    }

    /// Read the class-specific audio control header of `bytes` in `version`.
    ///
    /// # Errors
    ///
    /// [`DescriptorError::Truncated`] when `bytes` holds fewer bytes than the header or its
    /// `bLength` claims, and [`DescriptorError::NotThatDescriptor`] for another descriptor type or
    /// subtype, a `bLength` below the header's layout, or a version 1.0 collection longer than the
    /// descriptor.
    ///
    /// # Examples
    ///
    /// The header of a version 1.0 function that collects streaming interfaces 1 and 2:
    /// ```
    /// use universal_serial_bus_host::audio::{AudioControlHeader, AudioVersion};
    ///
    /// # fn main() -> Result<(), universal_serial_bus_host::DescriptorError> {
    /// let header = AudioControlHeader::parse(&[10, 0x24, 1, 0, 1, 0x83, 0, 2, 1, 2], AudioVersion::One)?;
    /// assert_eq!((header.total_length_bytes(), header.streaming_interface_numbers()), (0x83, &[1, 2][..]));
    /// # Ok(())
    /// # }
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn parse(bytes: &'a [u8], version: AudioVersion) -> Result<Self, DescriptorError> {
        match version {
            AudioVersion::One => {
                let descriptor = class_descriptor(
                    bytes,
                    CLASS_SPECIFIC_INTERFACE_DESCRIPTOR_TYPE,
                    AUDIO_CONTROL_HEADER,
                    8,
                )?;
                let collections = usize::from(descriptor[7]);
                if descriptor.len() < 8 + collections {
                    return Err(DescriptorError::NotThatDescriptor);
                }
                Ok(Self {
                    version,
                    total_length_bytes: u16_at(descriptor, 5),
                    collections: &descriptor[8..8 + collections],
                    category: None,
                    controls: None,
                })
            }
            AudioVersion::Two => {
                let descriptor = class_descriptor(
                    bytes,
                    CLASS_SPECIFIC_INTERFACE_DESCRIPTOR_TYPE,
                    AUDIO_CONTROL_HEADER,
                    9,
                )?;
                Ok(Self {
                    version,
                    total_length_bytes: u16_at(descriptor, 6),
                    collections: &[],
                    category: Some(descriptor[5]),
                    controls: Some(descriptor[8]),
                })
            }
        }
    }
}

/// **An input terminal descriptor** (version 1.0 section 4.3.2, version 2.0 section 4.3.2): the terminal the
/// function's audio enters at, its type and channels, and in version 2.0 the clock source and controls.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InputTerminal {
    id: u8,
    terminal_type: u16,
    associated_terminal: u8,
    channels: u8,
    channel_configuration: u32,
    clock_source: Option<u8>,
    controls: Option<u16>,
}

impl InputTerminal {
    /// `bTerminalID`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn id(&self) -> u8 {
        self.id
    }

    /// `wTerminalType`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn terminal_type(&self) -> u16 {
        self.terminal_type
    }

    /// `bAssocTerminal`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn associated_terminal(&self) -> u8 {
        self.associated_terminal
    }

    /// `bNrChannels`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn channels(&self) -> u8 {
        self.channels
    }

    /// `wChannelConfig` or `bmChannelConfig`, as a 32-bit value.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn channel_configuration(&self) -> u32 {
        self.channel_configuration
    }

    /// `bCSourceID`, in version 2.0.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn clock_source(&self) -> Option<u8> {
        self.clock_source
    }

    /// `bmControls`, in version 2.0.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn controls(&self) -> Option<u16> {
        self.controls
    }

    /// Read an input terminal of `version`.
    ///
    /// # Errors
    ///
    /// [`DescriptorError::Truncated`] when `bytes` is shorter than the terminal, and
    /// [`DescriptorError::NotThatDescriptor`] for another descriptor type or subtype or a
    /// `bLength` below the layout.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::audio::{AudioVersion, InputTerminal};
    ///
    /// # fn main() -> Result<(), universal_serial_bus_host::DescriptorError> {
    /// let bytes = [12, 0x24, 2, 7, 0x01, 0x02, 0, 2, 0x03, 0, 0, 0];
    /// let terminal = InputTerminal::parse(&bytes, AudioVersion::One)?;
    /// assert_eq!((terminal.id(), terminal.terminal_type(), terminal.channels()), (7, 0x0201, 2));
    /// # Ok(())
    /// # }
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn parse(bytes: &[u8], version: AudioVersion) -> Result<Self, DescriptorError> {
        match version {
            AudioVersion::One => {
                let descriptor = class_descriptor(
                    bytes,
                    CLASS_SPECIFIC_INTERFACE_DESCRIPTOR_TYPE,
                    INPUT_TERMINAL,
                    12,
                )?;
                Ok(Self {
                    id: descriptor[3],
                    terminal_type: u16_at(descriptor, 4),
                    associated_terminal: descriptor[6],
                    channels: descriptor[7],
                    channel_configuration: u32::from(u16_at(descriptor, 8)),
                    clock_source: None,
                    controls: None,
                })
            }
            AudioVersion::Two => {
                let descriptor = class_descriptor(
                    bytes,
                    CLASS_SPECIFIC_INTERFACE_DESCRIPTOR_TYPE,
                    INPUT_TERMINAL,
                    17,
                )?;
                Ok(Self {
                    id: descriptor[3],
                    terminal_type: u16_at(descriptor, 4),
                    associated_terminal: descriptor[6],
                    channels: descriptor[8],
                    channel_configuration: u32_at(descriptor, 9),
                    clock_source: Some(descriptor[7]),
                    controls: Some(u16_at(descriptor, 14)),
                })
            }
        }
    }
}

/// **An output terminal descriptor** (version 1.0 section 4.3.2, version 2.0 section 4.3.2): the terminal the
/// function's audio leaves at, and the unit or terminal it reads.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutputTerminal {
    id: u8,
    terminal_type: u16,
    associated_terminal: u8,
    source: u8,
    clock_source: Option<u8>,
    controls: Option<u16>,
}

impl OutputTerminal {
    /// `bTerminalID`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn id(&self) -> u8 {
        self.id
    }

    /// `wTerminalType`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn terminal_type(&self) -> u16 {
        self.terminal_type
    }

    /// `bAssocTerminal`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn associated_terminal(&self) -> u8 {
        self.associated_terminal
    }

    /// `bSourceID`: the unit or terminal this terminal reads.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn source(&self) -> u8 {
        self.source
    }

    /// `bCSourceID`, in version 2.0.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn clock_source(&self) -> Option<u8> {
        self.clock_source
    }

    /// `bmControls`, in version 2.0.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn controls(&self) -> Option<u16> {
        self.controls
    }

    /// Read an output terminal of `version`.
    ///
    /// # Errors
    ///
    /// As [`InputTerminal::parse`] refuses.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::audio::{AudioVersion, OutputTerminal};
    ///
    /// # fn main() -> Result<(), universal_serial_bus_host::DescriptorError> {
    /// let bytes = [9, 0x24, 3, 8, 0x01, 0x03, 0, 7, 0];
    /// let terminal = OutputTerminal::parse(&bytes, AudioVersion::One)?;
    /// assert_eq!((terminal.id(), terminal.terminal_type(), terminal.source()), (8, 0x0301, 7));
    /// # Ok(())
    /// # }
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn parse(bytes: &[u8], version: AudioVersion) -> Result<Self, DescriptorError> {
        match version {
            AudioVersion::One => {
                let descriptor = class_descriptor(
                    bytes,
                    CLASS_SPECIFIC_INTERFACE_DESCRIPTOR_TYPE,
                    OUTPUT_TERMINAL,
                    9,
                )?;
                Ok(Self {
                    id: descriptor[3],
                    terminal_type: u16_at(descriptor, 4),
                    associated_terminal: descriptor[6],
                    source: descriptor[7],
                    clock_source: None,
                    controls: None,
                })
            }
            AudioVersion::Two => {
                let descriptor = class_descriptor(
                    bytes,
                    CLASS_SPECIFIC_INTERFACE_DESCRIPTOR_TYPE,
                    OUTPUT_TERMINAL,
                    12,
                )?;
                Ok(Self {
                    id: descriptor[3],
                    terminal_type: u16_at(descriptor, 4),
                    associated_terminal: descriptor[6],
                    source: descriptor[7],
                    clock_source: Some(descriptor[8]),
                    controls: Some(u16_at(descriptor, 9)),
                })
            }
        }
    }
}

/// **A feature unit descriptor** (version 1.0 section 4.3.2.7, version 2.0 section 4.3.2.7): the unit that
/// mutes and sets the volume of each channel. Its controls are one bit field per channel, master
/// first, and bit 0 of a field is mute and bit 1 volume.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FeatureUnit<'a> {
    pub(super) unit: u8,
    pub(super) source: u8,
    pub(super) control_size_bytes: u8,
    pub(super) controls: &'a [u8],
    pub(super) version: AudioVersion,
}

impl<'a> FeatureUnit<'a> {
    /// `bUnitID`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn unit(&self) -> u8 {
        self.unit
    }

    /// `bSourceID`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn source(&self) -> u8 {
        self.source
    }

    /// How many bytes one channel's control field holds: `bControlSize` in version 1.0, and 4 in version 2.0,
    /// which leaves the field out of the descriptor.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "bControlSize")]
    #[must_use]
    pub const fn control_size_bytes(&self) -> u8 {
        self.control_size_bytes
    }

    /// The control fields: master first, then each channel.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn controls(&self) -> &'a [u8] {
        self.controls
    }

    /// How many channels the unit controls, master excluded. A descriptor of at most 255 bytes
    /// holds fewer than 255 control fields, so the count fits a byte.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn channels(&self) -> u8 {
        (self.controls.len() / self.control_size_bytes as usize - 1) as u8
    }

    /// The control field of `channel`, where 0 is the master and 1 to [`Self::channels`] are the
    /// channels.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub fn channel_control(&self, channel: u8) -> Option<&'a [u8]> {
        let size = usize::from(self.control_size_bytes);
        let start = usize::from(channel).checked_mul(size)?;
        let end = start.checked_add(size)?;
        self.controls.get(start..end)
    }

    /// Whether the host can set control `number` (1 for mute, 2 for volume) of `channel`.
    ///
    /// Version 1.0 gives each control one bit, bit `number - 1`, set when the control is present;
    /// a present control takes `SET_CUR`. Version 2.0 gives each control two bits, bits
    /// `2 * number - 1` and `2 * number - 2`: 0b11 when the host can set it, 0b01 when it can only
    /// read it, and 0b10 is not allowed (version 2.0 section 4.7.2.8). Only 0b11 counts, as OpenBSD's
    /// `uaudio` keeps only the controls the host can program.
    fn is_host_settable(&self, channel: u8, number: u32) -> bool {
        let Some(control) = self.channel_control(channel) else {
            return false;
        };
        let bitmap = u32::from_le_bytes([
            control[0],
            control.get(1).copied().unwrap_or(0),
            control.get(2).copied().unwrap_or(0),
            control.get(3).copied().unwrap_or(0),
        ]);
        match self.version {
            AudioVersion::One => bitmap >> (number - 1) & 1 == 1,
            AudioVersion::Two => bitmap >> (2 * (number - 1)) & 0b11 == 0b11,
        }
    }

    /// Whether the host can set `channel`'s `MUTE_CONTROL`: bit 0 in version 1.0, and bits 1:0
    /// both set in version 2.0.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub fn supports_mute(&self, channel: u8) -> bool {
        self.is_host_settable(channel, 1)
    }

    /// Whether the host can set `channel`'s `VOLUME_CONTROL`: bit 1 in version 1.0, and bits 3:2
    /// both set in version 2.0.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub fn supports_volume(&self, channel: u8) -> bool {
        self.is_host_settable(channel, 2)
    }

    /// Read a feature unit of `version`.
    ///
    /// # Errors
    ///
    /// [`DescriptorError::Truncated`] when `bytes` is shorter than the unit, and
    /// [`DescriptorError::NotThatDescriptor`] for another descriptor type or subtype, a
    /// `bLength` below the layout, a version 1.0 `bControlSize` of zero, or controls that do not tile
    /// whole fields.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::audio::{AudioVersion, FeatureUnit};
    ///
    /// # fn main() -> Result<(), universal_serial_bus_host::DescriptorError> {
    /// let bytes = [13, 0x24, 6, 7, 5, 2, 0x03, 0, 0x02, 0, 0x02, 0, 0];
    /// let unit = FeatureUnit::parse(&bytes, AudioVersion::One)?;
    /// assert_eq!((unit.unit(), unit.source(), unit.channels()), (7, 5, 2));
    /// assert!(unit.supports_mute(0) && unit.supports_volume(0));
    /// # Ok(())
    /// # }
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn parse(bytes: &'a [u8], version: AudioVersion) -> Result<Self, DescriptorError> {
        match version {
            AudioVersion::One => {
                let descriptor = class_descriptor(
                    bytes,
                    CLASS_SPECIFIC_INTERFACE_DESCRIPTOR_TYPE,
                    FEATURE_UNIT,
                    8,
                )?;
                let control_size = descriptor[5];
                let controls = &descriptor[6..descriptor.len() - 1];
                if control_size == 0
                    || controls.is_empty()
                    || controls.len() % usize::from(control_size) != 0
                {
                    return Err(DescriptorError::NotThatDescriptor);
                }
                Ok(Self {
                    unit: descriptor[3],
                    source: descriptor[4],
                    control_size_bytes: control_size,
                    controls,
                    version,
                })
            }
            AudioVersion::Two => {
                let descriptor = class_descriptor(
                    bytes,
                    CLASS_SPECIFIC_INTERFACE_DESCRIPTOR_TYPE,
                    FEATURE_UNIT,
                    10,
                )?;
                let controls = &descriptor[5..descriptor.len() - 1];
                if controls.is_empty() || controls.len() % 4 != 0 {
                    return Err(DescriptorError::NotThatDescriptor);
                }
                Ok(Self {
                    unit: descriptor[3],
                    source: descriptor[4],
                    control_size_bytes: 4,
                    controls,
                    version,
                })
            }
        }
    }
}

/// **A mixer unit descriptor** (version 1.0 section 4.3.2.4, version 2.0 section 4.3.2.4): the unit that mixes
/// its input pins into channels.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MixerUnit<'a> {
    unit: u8,
    sources: &'a [u8],
    channels: u8,
    channel_configuration: u32,
    controls: Option<&'a [u8]>,
}

impl<'a> MixerUnit<'a> {
    /// `bUnitID`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn unit(&self) -> u8 {
        self.unit
    }

    /// `baSourceID`: the units and terminals this mixer reads.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn sources(&self) -> &'a [u8] {
        self.sources
    }

    /// `bNrChannels`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn channels(&self) -> u8 {
        self.channels
    }

    /// `wChannelConfig` or `bmChannelConfig`, as a 32-bit value.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn channel_configuration(&self) -> u32 {
        self.channel_configuration
    }

    /// `bmMixerControls`, in version 2.0: one bit for each pair of an input channel and an output
    /// channel, set when that mix is programmable. Its length is whatever `bLength` leaves
    /// between `iChannelNames` and `bmControls`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn controls(&self) -> Option<&'a [u8]> {
        self.controls
    }

    /// Read a mixer unit of `version`.
    ///
    /// # Errors
    ///
    /// [`DescriptorError::Truncated`] or [`DescriptorError::NotThatDescriptor`] as the other
    /// parsers refuse.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn parse(bytes: &'a [u8], version: AudioVersion) -> Result<Self, DescriptorError> {
        match version {
            AudioVersion::One => {
                let descriptor = class_descriptor(
                    bytes,
                    CLASS_SPECIFIC_INTERFACE_DESCRIPTOR_TYPE,
                    MIXER_UNIT,
                    5,
                )?;
                let pins = usize::from(descriptor[4]);
                if descriptor.len() < 11 + pins {
                    return Err(DescriptorError::NotThatDescriptor);
                }
                Ok(Self {
                    unit: descriptor[3],
                    sources: &descriptor[5..5 + pins],
                    channels: descriptor[5 + pins],
                    channel_configuration: u32::from(u16_at(descriptor, 6 + pins)),
                    controls: None,
                })
            }
            AudioVersion::Two => {
                let descriptor = class_descriptor(
                    bytes,
                    CLASS_SPECIFIC_INTERFACE_DESCRIPTOR_TYPE,
                    MIXER_UNIT,
                    5,
                )?;
                let pins = usize::from(descriptor[4]);
                // bLength is 13 + p + N, where N bytes of bmMixerControls follow iChannelNames
                // and bmControls and iMixer close the descriptor (version 2.0 section 4.7.2.6).
                if descriptor.len() < 13 + pins {
                    return Err(DescriptorError::NotThatDescriptor);
                }
                Ok(Self {
                    unit: descriptor[3],
                    sources: &descriptor[5..5 + pins],
                    channels: descriptor[5 + pins],
                    channel_configuration: u32_at(descriptor, 6 + pins),
                    controls: Some(&descriptor[11 + pins..descriptor.len() - 2]),
                })
            }
        }
    }
}

/// **A selector unit descriptor** (version 1.0 section 4.3.2.5, version 2.0 section 4.3.2.5): the unit that
/// selects one of its input pins.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectorUnit<'a> {
    unit: u8,
    sources: &'a [u8],
    controls: Option<u8>,
}

impl<'a> SelectorUnit<'a> {
    /// `bUnitID`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn unit(&self) -> u8 {
        self.unit
    }

    /// `baSourceID`: the units and terminals this selector reads.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn sources(&self) -> &'a [u8] {
        self.sources
    }

    /// `bmControls`, in version 2.0.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn controls(&self) -> Option<u8> {
        self.controls
    }

    /// Read a selector unit of `version`.
    ///
    /// # Errors
    ///
    /// [`DescriptorError::Truncated`] or [`DescriptorError::NotThatDescriptor`] as the other
    /// parsers refuse.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn parse(bytes: &'a [u8], version: AudioVersion) -> Result<Self, DescriptorError> {
        let descriptor = class_descriptor(
            bytes,
            CLASS_SPECIFIC_INTERFACE_DESCRIPTOR_TYPE,
            SELECTOR_UNIT,
            5,
        )?;
        let pins = usize::from(descriptor[4]);
        let minimum = match version {
            AudioVersion::One => 6 + pins,
            AudioVersion::Two => 7 + pins,
        };
        if descriptor.len() < minimum {
            return Err(DescriptorError::NotThatDescriptor);
        }
        Ok(Self {
            unit: descriptor[3],
            sources: &descriptor[5..5 + pins],
            controls: match version {
                AudioVersion::One => None,
                AudioVersion::Two => Some(descriptor[5 + pins]),
            },
        })
    }
}

/// **A clock source descriptor** (version 2.0 section 4.3.2.7): the clock the function runs on.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClockSource {
    clock: u8,
    attributes: u8,
    controls: u8,
    associated_terminal: u8,
}

impl ClockSource {
    /// `bClockID`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn clock(&self) -> u8 {
        self.clock
    }

    /// `bmAttributes`: the clock type in bits 1:0 and the synchronous-to-Start of Frame (SOF) flag in bit 2.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "bmAttributes")]
    #[must_use]
    pub const fn attributes(&self) -> u8 {
        self.attributes
    }

    /// `bmControls`: the frequency and validity controls in bits 3:0.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "bmControls")]
    #[must_use]
    pub const fn controls(&self) -> u8 {
        self.controls
    }

    /// `bAssocTerminal`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn associated_terminal(&self) -> u8 {
        self.associated_terminal
    }

    /// Read a clock source descriptor.
    ///
    /// # Errors
    ///
    /// [`DescriptorError::Truncated`] or [`DescriptorError::NotThatDescriptor`] as the other
    /// parsers refuse.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn parse(bytes: &[u8]) -> Result<Self, DescriptorError> {
        let descriptor = class_descriptor(
            bytes,
            CLASS_SPECIFIC_INTERFACE_DESCRIPTOR_TYPE,
            CLOCK_SOURCE,
            8,
        )?;
        Ok(Self {
            clock: descriptor[3],
            attributes: descriptor[4],
            controls: descriptor[5],
            associated_terminal: descriptor[6],
        })
    }
}

/// **A clock selector descriptor** (version 2.0 section 4.3.2.8): the unit that selects one of its clock
/// sources.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClockSelector<'a> {
    clock: u8,
    sources: &'a [u8],
    controls: u8,
}

impl<'a> ClockSelector<'a> {
    /// `bClockID`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn clock(&self) -> u8 {
        self.clock
    }

    /// `baCSourceID`: the clock sources this selector reads.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "baCSourceID")]
    #[must_use]
    pub const fn sources(&self) -> &'a [u8] {
        self.sources
    }

    /// `bmControls`: bit 0 is the clock selector control.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "bmControls")]
    #[must_use]
    pub const fn controls(&self) -> u8 {
        self.controls
    }

    /// Read a clock selector descriptor.
    ///
    /// # Errors
    ///
    /// [`DescriptorError::Truncated`] or [`DescriptorError::NotThatDescriptor`] as the other
    /// parsers refuse.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn parse(bytes: &'a [u8]) -> Result<Self, DescriptorError> {
        let descriptor = class_descriptor(
            bytes,
            CLASS_SPECIFIC_INTERFACE_DESCRIPTOR_TYPE,
            CLOCK_SELECTOR,
            5,
        )?;
        let pins = usize::from(descriptor[4]);
        if descriptor.len() < 7 + pins {
            return Err(DescriptorError::NotThatDescriptor);
        }
        Ok(Self {
            clock: descriptor[3],
            sources: &descriptor[5..5 + pins],
            controls: descriptor[5 + pins],
        })
    }
}

/// **A unit this module does not read in full**, kept so a caller can see the topology whole: a
/// processing unit, an extension unit, a clock multiplier or a sample rate converter, by its
/// subtype and ID.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OtherUnit {
    subtype: u8,
    unit: u8,
}

impl OtherUnit {
    /// `bDescriptorSubtype`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn subtype(&self) -> u8 {
        self.subtype
    }

    /// The unit or clock ID in `bUnitID` or `bClockID`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn unit(&self) -> u8 {
        self.unit
    }

    /// Read the subtype and ID of a unit this module does not read in full.
    ///
    /// # Errors
    ///
    /// [`DescriptorError::Truncated`] or [`DescriptorError::NotThatDescriptor`] as the other
    /// parsers refuse.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn parse(bytes: &[u8]) -> Result<Self, DescriptorError> {
        let descriptor = class_descriptor(
            bytes,
            CLASS_SPECIFIC_INTERFACE_DESCRIPTOR_TYPE,
            bytes.get(2).copied().unwrap_or(0),
            4,
        )?;
        Ok(Self {
            subtype: descriptor[2],
            unit: descriptor[3],
        })
    }
}

/// **The streaming interface's general descriptor** (version 1.0 section 3.7.1.1, version 2.0 section
/// 4.5.1): the terminal the stream links to, the format tag or type, and in version 2.0 the channels.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamingGeneral {
    terminal_link: u8,
    format_tag: Option<u16>,
    controls: Option<u8>,
    format_type: Option<u8>,
    formats: Option<u32>,
    channels: Option<u8>,
    channel_configuration: Option<u32>,
}

impl StreamingGeneral {
    /// `bTerminalLink`: the terminal this stream carries audio for.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "bTerminalLink")]
    #[must_use]
    pub const fn terminal_link(&self) -> u8 {
        self.terminal_link
    }

    /// `wFormatTag`: the format in version 1.0, 0x0001 for pulse-code modulation (PCM).
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "wFormatTag")]
    #[must_use]
    pub const fn format_tag(&self) -> Option<u16> {
        self.format_tag
    }

    /// `bmControls`, in version 2.0.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "bmControls")]
    #[must_use]
    pub const fn controls(&self) -> Option<u8> {
        self.controls
    }

    /// `bFormatType`, in version 2.0.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn format_type(&self) -> Option<u8> {
        self.format_type
    }

    /// `bmFormats`: the format bits a version 2.0 stream carries, bit 0 for PCM.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "bmFormats")]
    #[must_use]
    pub const fn formats(&self) -> Option<u32> {
        self.formats
    }

    /// `bNrChannels`, in version 2.0.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn channels(&self) -> Option<u8> {
        self.channels
    }

    /// `bmChannelConfig`, in version 2.0.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "bmChannelConfig")]
    #[must_use]
    pub const fn channel_configuration(&self) -> Option<u32> {
        self.channel_configuration
    }

    /// Read the general descriptor of `version`.
    ///
    /// # Errors
    ///
    /// [`DescriptorError::Truncated`] or [`DescriptorError::NotThatDescriptor`] as the other
    /// parsers refuse.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn parse(bytes: &[u8], version: AudioVersion) -> Result<Self, DescriptorError> {
        match version {
            AudioVersion::One => {
                let descriptor = class_descriptor(
                    bytes,
                    CLASS_SPECIFIC_INTERFACE_DESCRIPTOR_TYPE,
                    AUDIO_STREAMING_GENERAL,
                    7,
                )?;
                Ok(Self {
                    terminal_link: descriptor[3],
                    format_tag: Some(u16_at(descriptor, 5)),
                    controls: None,
                    format_type: None,
                    formats: None,
                    channels: None,
                    channel_configuration: None,
                })
            }
            AudioVersion::Two => {
                let descriptor = class_descriptor(
                    bytes,
                    CLASS_SPECIFIC_INTERFACE_DESCRIPTOR_TYPE,
                    AUDIO_STREAMING_GENERAL,
                    16,
                )?;
                Ok(Self {
                    terminal_link: descriptor[3],
                    format_tag: None,
                    controls: Some(descriptor[4]),
                    format_type: Some(descriptor[5]),
                    formats: Some(u32_at(descriptor, 6)),
                    channels: Some(descriptor[10]),
                    channel_configuration: Some(u32_at(descriptor, 11)),
                })
            }
        }
    }
}

/// **The sample rates a format offers**, as the format descriptor states them.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SampleRates<'a> {
    /// A continuous range, in Hz.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Continuous {
        /// `tSamFreq[1]`, the lowest rate.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        minimum_hertz: u32,
        /// `tSamFreq[2]`, the highest rate.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        maximum_hertz: u32,
    },
    /// Discrete rates, each three bytes little-endian, in Hz.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Discrete(&'a [u8]),
    /// No rates in the format descriptor: version 2.0 takes them from the clock source.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Unspecified,
}

impl<'a> SampleRates<'a> {
    /// The discrete rates as an iterator, empty for a continuous range or for version 2.0.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn discrete(&self) -> impl Iterator<Item = u32> + 'a {
        let rates = match self {
            Self::Discrete(rates) => *rates,
            Self::Continuous { .. } | Self::Unspecified => &[],
        };
        rates
            .chunks_exact(3)
            .map(|rate| u32::from(rate[0]) | u32::from(rate[1]) << 8 | u32::from(rate[2]) << 16)
    }
}

/// **A streaming format descriptor** (version 1.0 section 3.7.2.2, version 2.0 section 4.5.1): the channel
/// count in version 1.0, the bytes and bits of a sample, and the rates in version 1.0.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioFormat<'a> {
    format_type: u8,
    channels: Option<u8>,
    subslot_size_bytes: u8,
    resolution_bits: u8,
    sample_rates: SampleRates<'a>,
}

impl<'a> AudioFormat<'a> {
    /// `bFormatType`: [`FORMAT_TYPE_I`] for PCM.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn format_type(&self) -> u8 {
        self.format_type
    }

    /// `bNrChannels`, in version 1.0; version 2.0 states it in the general descriptor.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn channels(&self) -> Option<u8> {
        self.channels
    }

    /// `bSubframeSize`: how many bytes one sample's channel occupies.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "bSubframeSize")]
    #[doc(alias = "bSubslotSize")]
    #[must_use]
    pub const fn subslot_size_bytes(&self) -> u8 {
        self.subslot_size_bytes
    }

    /// `bBitResolution`: how many bits of each subframe carry a sample.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "bBitResolution")]
    #[must_use]
    pub const fn resolution_bits(&self) -> u8 {
        self.resolution_bits
    }

    /// The rates the format offers.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn sample_rates(&self) -> SampleRates<'a> {
        self.sample_rates
    }

    /// Read a format descriptor of `version`.
    ///
    /// # Errors
    ///
    /// [`DescriptorError::Truncated`] when `bytes` is shorter than the format or its rates, and
    /// [`DescriptorError::NotThatDescriptor`] for another descriptor type or subtype, a
    /// `bLength` below the layout, a format other than Type I, whose layout differs, or a continuous range whose
    /// minimum is above its maximum.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::audio::{AudioFormat, AudioVersion, SampleRates};
    ///
    /// # fn main() -> Result<(), universal_serial_bus_host::DescriptorError> {
    /// let bytes = [11, 0x24, 2, 1, 2, 2, 16, 1, 0x44, 0xac, 0];
    /// let format = AudioFormat::parse(&bytes, AudioVersion::One)?;
    /// assert_eq!((format.channels(), format.subslot_size_bytes(), format.resolution_bits()), (Some(2), 2, 16));
    /// assert_eq!(format.sample_rates().discrete().collect::<Vec<u32>>(), [44_100]);
    /// # Ok(())
    /// # }
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn parse(bytes: &'a [u8], version: AudioVersion) -> Result<Self, DescriptorError> {
        match version {
            AudioVersion::One => {
                let descriptor = class_descriptor(
                    bytes,
                    CLASS_SPECIFIC_INTERFACE_DESCRIPTOR_TYPE,
                    FORMAT_TYPE,
                    8,
                )?;
                if descriptor[3] != FORMAT_TYPE_I {
                    return Err(DescriptorError::NotThatDescriptor);
                }
                let sample_rates = match descriptor[7] {
                    0 => {
                        if descriptor.len() < 14 {
                            return Err(DescriptorError::NotThatDescriptor);
                        }
                        let minimum_hertz = u24_at(descriptor, 8);
                        let maximum_hertz = u24_at(descriptor, 11);
                        if minimum_hertz > maximum_hertz {
                            return Err(DescriptorError::NotThatDescriptor);
                        }
                        SampleRates::Continuous {
                            minimum_hertz,
                            maximum_hertz,
                        }
                    }
                    count => {
                        let rates = 8 + 3 * usize::from(count);
                        if descriptor.len() < rates {
                            return Err(DescriptorError::NotThatDescriptor);
                        }
                        SampleRates::Discrete(&descriptor[8..rates])
                    }
                };
                Ok(Self {
                    format_type: descriptor[3],
                    channels: Some(descriptor[4]),
                    subslot_size_bytes: descriptor[5],
                    resolution_bits: descriptor[6],
                    sample_rates,
                })
            }
            AudioVersion::Two => {
                let descriptor = class_descriptor(
                    bytes,
                    CLASS_SPECIFIC_INTERFACE_DESCRIPTOR_TYPE,
                    FORMAT_TYPE,
                    6,
                )?;
                if descriptor[3] != FORMAT_TYPE_I {
                    return Err(DescriptorError::NotThatDescriptor);
                }
                Ok(Self {
                    format_type: descriptor[3],
                    channels: None,
                    subslot_size_bytes: descriptor[4],
                    resolution_bits: descriptor[5],
                    sample_rates: SampleRates::Unspecified,
                })
            }
        }
    }
}

/// **A class-specific streaming endpoint descriptor** (version 1.0 section 3.7.2.1, version 2.0 section
/// 4.5.1): what the endpoint does beyond moving bytes.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamingEndpointDescriptor {
    attributes: u8,
    controls: Option<u8>,
    lock_delay_units: u8,
    lock_delay: u16,
}

impl StreamingEndpointDescriptor {
    /// `bmAttributes`: in version 1.0, bit 0 says the endpoint takes a sampling frequency and bit 1 a
    /// pitch control.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "bmAttributes")]
    #[must_use]
    pub const fn attributes(&self) -> u8 {
        self.attributes
    }

    /// `bmControls`, in version 2.0.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "bmControls")]
    #[must_use]
    pub const fn controls(&self) -> Option<u8> {
        self.controls
    }

    /// `bLockDelayUnits`: 0 undefined, 1 milliseconds, 2 decoded PCM samples.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "bLockDelayUnits")]
    #[must_use]
    pub const fn lock_delay_units(&self) -> u8 {
        self.lock_delay_units
    }

    /// `wLockDelay`: the delay the unit names.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "wLockDelay")]
    #[must_use]
    pub const fn lock_delay(&self) -> u16 {
        self.lock_delay
    }

    /// Read a class-specific streaming endpoint descriptor of `version`.
    ///
    /// # Errors
    ///
    /// [`DescriptorError::Truncated`] or [`DescriptorError::NotThatDescriptor`] as the other
    /// parsers refuse.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn parse(bytes: &[u8], version: AudioVersion) -> Result<Self, DescriptorError> {
        match version {
            AudioVersion::One => {
                let descriptor = class_descriptor(
                    bytes,
                    CLASS_SPECIFIC_ENDPOINT_DESCRIPTOR_TYPE,
                    ENDPOINT_GENERAL,
                    7,
                )?;
                Ok(Self {
                    attributes: descriptor[3],
                    controls: None,
                    lock_delay_units: descriptor[4],
                    lock_delay: u16_at(descriptor, 5),
                })
            }
            AudioVersion::Two => {
                let descriptor = class_descriptor(
                    bytes,
                    CLASS_SPECIFIC_ENDPOINT_DESCRIPTOR_TYPE,
                    ENDPOINT_GENERAL,
                    8,
                )?;
                Ok(Self {
                    attributes: descriptor[3],
                    controls: Some(descriptor[4]),
                    lock_delay_units: descriptor[5],
                    lock_delay: u16_at(descriptor, 6),
                })
            }
        }
    }
}

/// The descriptor at `bytes`, checked to be `descriptor_type` and `subtype` and at least
/// `minimum` bytes, cut to its `bLength`.
fn class_descriptor(
    bytes: &[u8],
    descriptor_type: u8,
    subtype: u8,
    minimum: usize,
) -> Result<&[u8], DescriptorError> {
    if bytes.len() < minimum {
        return Err(DescriptorError::Truncated);
    }
    let length = usize::from(bytes[0]);
    if length < minimum || bytes[1] != descriptor_type || bytes[2] != subtype {
        return Err(DescriptorError::NotThatDescriptor);
    }
    if length > bytes.len() {
        return Err(DescriptorError::Truncated);
    }
    Ok(&bytes[..length])
}

fn u16_at(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}

fn u24_at(bytes: &[u8], at: usize) -> u32 {
    u32::from(bytes[at]) | u32::from(bytes[at + 1]) << 8 | u32::from(bytes[at + 2]) << 16
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}
