use super::{
    AudioControlHeader, AudioFormat, AudioVersion, ClockSelector, ClockSource, Entity, FeatureUnit,
    InputTerminal, MixerUnit, OutputTerminal, SamplingFrequencyTarget, SelectorUnit,
    StreamingEndpointDescriptor, StreamingGeneral, get_mute, get_sampling_frequency, get_volume,
    set_mute, set_sampling_frequency, set_volume,
};

/// Falsification: replayable `falsifications/audio.verification.the_audio_control_header_reader_is_total.patch`
/// **The audio control header reader never panics, and accepts only a header of the version it
/// was asked for**: the class-specific interface type, the header subtype, a length that holds
/// the header, and in version 1.0 a collection that fits its descriptor.
#[kani::proof]
fn the_audio_control_header_reader_is_total() {
    let bytes: [u8; 16] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= bytes.len());
    for version in [AudioVersion::One, AudioVersion::Two] {
        if let Ok(header) = AudioControlHeader::parse(&bytes[..len], version) {
            assert!(bytes[1] == 0x24 && bytes[2] == 1, "the class header");
            assert!(header.version() == version, "the version asked for");
            if version == AudioVersion::One {
                assert!(
                    header.total_length_bytes() == u16::from_le_bytes([bytes[5], bytes[6]]),
                    "the total from its field"
                );
                assert!(
                    header.streaming_interface_numbers().len() == usize::from(bytes[7]),
                    "the streaming interface numbers from their field"
                );
            } else {
                assert!(
                    header.total_length_bytes() == u16::from_le_bytes([bytes[6], bytes[7]]),
                    "the total from its field"
                );
                assert!(header.category() == Some(bytes[5]), "the category");
            }
        }
    }
    kani::cover!(bytes.len() >= 9);
}

/// Falsification: replayable `falsifications/audio.verification.the_input_terminal_reader_is_total.patch`
/// **The input terminal reader never panics, and accepts only an input terminal**, reading its
/// ID, type, channels and clock source from the bytes each version lays them at.
#[kani::proof]
fn the_input_terminal_reader_is_total() {
    let bytes: [u8; 20] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= bytes.len());
    for version in [AudioVersion::One, AudioVersion::Two] {
        if let Ok(terminal) = InputTerminal::parse(&bytes[..len], version) {
            assert!(bytes[1] == 0x24 && bytes[2] == 2, "an input terminal");
            assert!(terminal.id() == bytes[3], "the terminal ID");
            assert!(
                terminal.terminal_type() == u16::from_le_bytes([bytes[4], bytes[5]]),
                "the terminal type"
            );
            if version == AudioVersion::Two {
                assert!(
                    terminal.clock_source() == Some(bytes[7]),
                    "its clock source"
                );
            }
        }
    }
    kani::cover!(len >= 12);
}

/// Falsification: replayable `falsifications/audio.verification.the_output_terminal_reader_is_total.patch`
/// **The output terminal reader never panics, and accepts only an output terminal**, reading
/// its ID, type and source from the bytes each version lays them at.
#[kani::proof]
fn the_output_terminal_reader_is_total() {
    let bytes: [u8; 16] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= bytes.len());
    for version in [AudioVersion::One, AudioVersion::Two] {
        if let Ok(terminal) = OutputTerminal::parse(&bytes[..len], version) {
            assert!(bytes[1] == 0x24 && bytes[2] == 3, "an output terminal");
            assert!(terminal.id() == bytes[3], "the terminal ID");
            assert!(terminal.source() == bytes[7], "the source ID");
            if version == AudioVersion::Two {
                assert!(
                    terminal.clock_source() == Some(bytes[8]),
                    "its clock source"
                );
            }
        }
    }
    kani::cover!(len >= 9);
}

/// Falsification: replayable `falsifications/audio.verification.the_feature_unit_reader_is_total.patch`
/// **The feature unit reader never panics, and accepts only controls that tile whole fields**:
/// in version 1.0 a nonzero control size that divides the fields, and in version 2.0 fields of four bytes.
/// Mute and volume are settable by one bit each in version 1.0 and by two set bits each in version 2.0.
#[kani::proof]
fn the_feature_unit_reader_is_total() {
    let bytes: [u8; 40] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= bytes.len());
    for version in [AudioVersion::One, AudioVersion::Two] {
        if let Ok(unit) = FeatureUnit::parse(&bytes[..len], version) {
            assert!(bytes[1] == 0x24 && bytes[2] == 6, "a feature unit");
            assert!(
                unit.unit() == bytes[3] && unit.source() == bytes[4],
                "the IDs"
            );
            let size = usize::from(unit.control_size_bytes());
            let expected = match version {
                AudioVersion::One => usize::from(bytes[5]),
                AudioVersion::Two => 4,
            };
            assert!(size == expected, "the control size each version lays out");
            assert!(size != 0, "a control size");
            assert!(unit.controls().len() % size == 0, "whole fields");
            assert!(
                unit.controls().len() >= size,
                "master and at least one control"
            );
            if version == AudioVersion::Two {
                assert!(size == 4, "four-byte fields");
            }
            let channel: u8 = kani::any();
            let (mute, volume) = match unit.channel_control(channel) {
                None => (false, false),
                Some(field) => match version {
                    AudioVersion::One => (field[0] & 0x01 != 0, field[0] & 0x02 != 0),
                    AudioVersion::Two => (field[0] & 0x03 == 0x03, field[0] & 0x0c == 0x0c),
                },
            };
            assert!(
                unit.supports_mute(channel) == mute && unit.supports_volume(channel) == volume,
                "one bit per control in version 1.0, two set bits in version 2.0"
            );
        }
    }
    kani::cover!(len >= 13);
}

/// Falsification: replayable `falsifications/audio.verification.the_mixer_unit_reader_is_total.patch`
/// **The mixer unit reader never panics, and accepts only sources that fit the descriptor**,
/// reading its channel count and channel configuration from their fields.
#[kani::proof]
fn the_mixer_unit_reader_is_total() {
    let bytes: [u8; 40] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= bytes.len());
    for version in [AudioVersion::One, AudioVersion::Two] {
        if let Ok(unit) = MixerUnit::parse(&bytes[..len], version) {
            assert!(bytes[1] == 0x24 && bytes[2] == 4, "a mixer unit");
            assert!(
                unit.sources().len() == usize::from(bytes[4]),
                "its source count"
            );
            let pins = unit.sources().len();
            assert!(unit.channels() == bytes[5 + pins], "its channel count");
            if version == AudioVersion::One {
                assert!(
                    unit.channel_configuration()
                        == u32::from(u16::from_le_bytes([bytes[6 + pins], bytes[7 + pins]])),
                    "its channel configuration"
                );
            }
            if version == AudioVersion::Two {
                let length = usize::from(bytes[0]);
                assert!(length >= 13 + pins, "13 + p bytes at least");
                assert!(
                    unit.controls().map(<[u8]>::len) == Some(length - 13 - pins),
                    "bmMixerControls runs from iChannelNames to bmControls"
                );
            }
        }
    }
    kani::cover!(len >= 13);
}

/// Falsification: replayable `falsifications/audio.verification.the_selector_unit_reader_is_total.patch`
/// **The selector unit reader never panics, and accepts only sources that fit its descriptor**,
/// reading its unit ID and sources from their bytes.
#[kani::proof]
fn the_selector_unit_reader_is_total() {
    let bytes: [u8; 32] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= bytes.len());
    for version in [AudioVersion::One, AudioVersion::Two] {
        if let Ok(unit) = SelectorUnit::parse(&bytes[..len], version) {
            assert!(bytes[1] == 0x24 && bytes[2] == 5, "a selector unit");
            assert!(unit.unit() == bytes[3], "its unit ID");
            assert!(
                unit.sources().len() == usize::from(bytes[4]),
                "its source count"
            );
        }
    }
    kani::cover!(len >= 8);
}

/// Falsification: replayable `falsifications/audio.verification.the_clock_source_reader_is_total.patch`
/// **The clock source reader never panics, and accepts only an eight-byte clock source
/// descriptor**, reading its ID, attributes and controls from their bytes.
#[kani::proof]
fn the_clock_source_reader_is_total() {
    let bytes: [u8; 12] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= bytes.len());
    if let Ok(clock) = ClockSource::parse(&bytes[..len]) {
        assert!(bytes[1] == 0x24 && bytes[2] == 0x0a, "a clock source");
        assert!(clock.clock() == bytes[3], "its clock ID");
        assert!(clock.attributes() == bytes[4], "its attributes");
        assert!(clock.controls() == bytes[5], "its controls");
    }
    kani::cover!(len >= 8);
}

/// Falsification: replayable `falsifications/audio.verification.the_clock_selector_reader_is_total.patch`
/// **The clock selector reader never panics, and accepts only sources that fit its
/// descriptor**, reading its clock ID and controls from their bytes.
#[kani::proof]
fn the_clock_selector_reader_is_total() {
    let bytes: [u8; 32] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= bytes.len());
    if let Ok(selector) = ClockSelector::parse(&bytes[..len]) {
        assert!(bytes[1] == 0x24 && bytes[2] == 0x0b, "a clock selector");
        assert!(selector.clock() == bytes[3], "its clock ID");
        let pins = selector.sources().len();
        assert!(pins == usize::from(bytes[4]), "its source count");
        assert!(selector.controls() == bytes[5 + pins], "its controls");
    }
    kani::cover!(len >= 8);
}

/// Falsification: replayable `falsifications/audio.verification.the_streaming_general_reader_is_total.patch`
/// **The streaming general reader never panics, and accepts only its own descriptor**, reading
/// the terminal link from its byte and, in version 2.0, the format type and channels.
#[kani::proof]
fn the_streaming_general_reader_is_total() {
    let bytes: [u8; 20] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= bytes.len());
    for version in [AudioVersion::One, AudioVersion::Two] {
        if let Ok(general) = StreamingGeneral::parse(&bytes[..len], version) {
            assert!(
                bytes[1] == 0x24 && bytes[2] == 1,
                "a streaming general descriptor"
            );
            assert!(general.terminal_link() == bytes[3], "its terminal link");
            if version == AudioVersion::Two {
                assert!(general.channels() == Some(bytes[10]), "its channels");
                assert!(general.format_type() == Some(bytes[5]), "its format type");
            } else {
                assert!(
                    general.format_tag() == Some(u16::from_le_bytes([bytes[5], bytes[6]])),
                    "its format tag"
                );
            }
        }
    }
    kani::cover!(len >= 7);
}

/// Falsification: replayable `falsifications/audio.verification.the_audio_format_reader_is_total.patch`
/// **The format reader never panics, and accepts only a whole Type I format**: in version 1.0 with
/// a rate list that fits, and in version 2.0 of six bytes, with the sample fields where the
/// descriptor puts them.
#[kani::proof]
#[kani::unwind(12)]
fn the_audio_format_reader_is_total() {
    let bytes: [u8; 32] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= bytes.len());
    for version in [AudioVersion::One, AudioVersion::Two] {
        if let Ok(format) = AudioFormat::parse(&bytes[..len], version) {
            assert!(
                bytes[1] == 0x24 && bytes[2] == 2,
                "a format type descriptor"
            );
            assert!(bytes[3] == 1, "Type I in both versions");
            if version == AudioVersion::One {
                assert!(format.channels() == Some(bytes[4]), "its channels");
                assert!(format.subslot_size_bytes() == bytes[5], "its subframe size");
                assert!(format.resolution_bits() == bytes[6], "its resolution");
                if bytes[7] != 0 {
                    assert!(
                        format.sample_rates().discrete().count() == usize::from(bytes[7]),
                        "each discrete rate"
                    );
                }
            } else {
                assert!(format.subslot_size_bytes() == bytes[4], "its subslot size");
                assert!(format.resolution_bits() == bytes[5], "its resolution");
                assert!(
                    format.channels().is_none(),
                    "no channels in a version 2.0 format"
                );
            }
        }
    }
    kani::cover!(len >= 11);
}

/// Falsification: replayable `falsifications/audio.verification.the_streaming_endpoint_reader_is_total.patch`
/// **The class-specific endpoint reader never panics, and accepts only its own descriptor**,
/// reading the attributes, lock delay units and lock delay from their bytes.
#[kani::proof]
fn the_streaming_endpoint_reader_is_total() {
    let bytes: [u8; 12] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= bytes.len());
    for version in [AudioVersion::One, AudioVersion::Two] {
        if let Ok(descriptor) = StreamingEndpointDescriptor::parse(&bytes[..len], version) {
            assert!(
                bytes[1] == 0x25 && bytes[2] == 1,
                "a class-specific endpoint"
            );
            assert!(descriptor.attributes() == bytes[3], "its attributes");
            match version {
                AudioVersion::One => {
                    assert!(descriptor.lock_delay_units() == bytes[4], "its delay units");
                    assert!(
                        descriptor.lock_delay() == u16::from_le_bytes([bytes[5], bytes[6]]),
                        "its delay"
                    );
                }
                AudioVersion::Two => {
                    assert!(descriptor.controls() == Some(bytes[4]), "its controls");
                    assert!(descriptor.lock_delay_units() == bytes[5], "its delay units");
                    assert!(
                        descriptor.lock_delay() == u16::from_le_bytes([bytes[6], bytes[7]]),
                        "its delay"
                    );
                }
            }
        }
    }
    kani::cover!(len >= 8);
}

/// Falsification: replayable `falsifications/audio.verification.the_audio_requests_are_laid_out.patch`
/// **The audio requests never panic, and carry the class, recipient, request code, `wIndex` and
/// lengths each version gives them**: version 1.0 sampling frequency to an endpoint in three
/// bytes, version 2.0 sampling frequency to a clock source in four, and mute and volume to a
/// feature unit in one and two bytes. A request to an entity carries its ID in the high byte of
/// `wIndex` and its interface in the low byte, and version 2.0 reads with `CUR` (0x01) where
/// version 1.0 reads with `GET_CUR` (0x81).
#[kani::proof]
fn the_audio_requests_are_laid_out() {
    let address: u8 = kani::any();
    let entity = Entity::new(kani::any(), kani::any());
    let index = (u16::from(entity.id()) << 8) | u16::from(entity.interface());
    let channel: u8 = kani::any();

    let endpoint = SamplingFrequencyTarget::Endpoint(address);
    let set = set_sampling_frequency(endpoint);
    assert!(
        set.request_type.get() == 0x22 && set.request == 0x01,
        "version 1.0 sets to an endpoint"
    );
    assert!(
        set.value == 0x0100 && set.length_bytes == 3,
        "three bytes, frequency control"
    );
    assert!(set.index == u16::from(address), "the endpoint address");
    let get = get_sampling_frequency(endpoint);
    assert!(
        get.request_type.get() == 0xa2 && get.request == 0x81,
        "version 1.0 reads from an endpoint"
    );
    assert!(
        get.index == u16::from(address) && get.length_bytes == 3,
        "the same endpoint"
    );

    let clock = SamplingFrequencyTarget::ClockSource(entity);
    let set = set_sampling_frequency(clock);
    assert!(
        set.request_type.get() == 0x21 && set.request == 0x01,
        "version 2.0 sets to an interface"
    );
    assert!(
        set.value == 0x0100 && set.length_bytes == 4,
        "four bytes, frequency control"
    );
    assert!(set.index == index, "the clock source, then its interface");
    let get = get_sampling_frequency(clock);
    assert!(
        get.request_type.get() == 0xa1 && get.request == 0x01,
        "version 2.0 reads with CUR"
    );
    assert!(
        get.index == index && get.length_bytes == 4,
        "the same clock"
    );

    let version = if kani::any() {
        AudioVersion::One
    } else {
        AudioVersion::Two
    };
    let read = match version {
        AudioVersion::One => 0x81,
        AudioVersion::Two => 0x01,
    };
    for (set, get, control, length) in [
        (
            set_mute(version, entity, channel),
            get_mute(version, entity, channel),
            0x01,
            1,
        ),
        (
            set_volume(version, entity, channel),
            get_volume(version, entity, channel),
            0x02,
            2,
        ),
    ] {
        assert!(
            set.request_type.get() == 0x21 && set.request == 0x01,
            "sets from the host"
        );
        assert!(
            get.request_type.get() == 0xa1 && get.request == read,
            "reads to the host with this version's code"
        );
        for packet in [set, get] {
            assert!(
                packet.value == (control << 8) | u16::from(channel),
                "the control and the channel"
            );
            assert!(packet.index == index, "the unit, then its interface");
            assert!(
                packet.length_bytes == length,
                "one byte of mute, two of volume"
            );
        }
    }
}
