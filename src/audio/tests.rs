extern crate std;
use std::vec::Vec;

use super::*;
use crate::descriptor::INTERFACE_ASSOCIATION;

/// The 373-byte configuration a Logitech microphone sent, a version 1.0 function with two input
/// terminals and two streaming interfaces.
const UAC1_MICROPHONE: [u8; 373] = [
    0x09, 0x02, 0x75, 0x01, 0x04, 0x01, 0x04, 0xa0, 0x32, //
    0x09, 0x04, 0x00, 0x00, 0x01, 0x01, 0x01, 0x00, 0x05, //
    0x0a, 0x24, 0x01, 0x00, 0x01, 0x83, 0x00, 0x02, 0x01, 0x02, //
    0x0c, 0x24, 0x02, 0x07, 0x01, 0x02, 0x00, 0x02, 0x03, 0x00, 0x00, 0x00, //
    0x09, 0x24, 0x03, 0x0d, 0x01, 0x01, 0x07, 0x19, 0x00, //
    0x0d, 0x24, 0x06, 0x13, 0x07, 0x02, 0x01, 0x00, 0x02, 0x00, 0x02, 0x00, 0x00, //
    0x0c, 0x24, 0x02, 0x22, 0x01, 0x02, 0x00, 0x02, 0x03, 0x00, 0x00, 0x0f, //
    0x0d, 0x24, 0x06, 0x23, 0x07, 0x02, 0x01, 0x00, 0x02, 0x00, 0x02, 0x00, 0x00, //
    0x0d, 0x24, 0x04, 0x24, 0x02, 0x0a, 0x23, 0x02, 0x03, 0x00, 0x00, 0x00, 0x00, //
    0x0f, 0x24, 0x08, 0x19, 0xda, 0x0b, 0x01, 0x13, 0x02, 0x03, 0x00, 0x00, 0x01, 0x01,
    0x00, //
    0x0c, 0x24, 0x02, 0x0a, 0x01, 0x01, 0x00, 0x02, 0x03, 0x00, 0x00, 0x0a, //
    0x09, 0x24, 0x03, 0x10, 0x01, 0x03, 0x0a, 0x16, 0x00, //
    0x0d, 0x24, 0x06, 0x16, 0x24, 0x02, 0x01, 0x00, 0x02, 0x00, 0x02, 0x00, 0x00, //
    0x09, 0x05, 0x87, 0x03, 0x10, 0x00, 0x08, 0x00, 0x00, //
    0x09, 0x04, 0x01, 0x00, 0x00, 0x01, 0x02, 0x00, 0x05, //
    0x09, 0x04, 0x01, 0x01, 0x01, 0x01, 0x02, 0x00, 0x05, //
    0x07, 0x24, 0x01, 0x0d, 0x01, 0x01, 0x00, //
    0x0b, 0x24, 0x02, 0x01, 0x02, 0x02, 0x10, 0x01, 0x44, 0xac, 0x00, //
    0x09, 0x05, 0x81, 0x05, 0xe4, 0x00, 0x04, 0x00, 0x00, //
    0x07, 0x25, 0x01, 0x01, 0x00, 0x00, 0x00, //
    0x09, 0x04, 0x01, 0x02, 0x01, 0x01, 0x02, 0x00, 0x05, //
    0x07, 0x24, 0x01, 0x0d, 0x01, 0x01, 0x00, //
    0x0b, 0x24, 0x02, 0x01, 0x02, 0x02, 0x10, 0x01, 0x80, 0xbb, 0x00, //
    0x09, 0x05, 0x81, 0x05, 0xf8, 0x00, 0x04, 0x00, 0x00, //
    0x07, 0x25, 0x01, 0x01, 0x00, 0x00, 0x00, //
    0x09, 0x04, 0x02, 0x00, 0x00, 0x01, 0x02, 0x00, 0x05, //
    0x09, 0x04, 0x02, 0x01, 0x01, 0x01, 0x02, 0x00, 0x05, //
    0x07, 0x24, 0x01, 0x0a, 0x01, 0x01, 0x00, //
    0x0b, 0x24, 0x02, 0x01, 0x02, 0x02, 0x10, 0x01, 0x44, 0xac, 0x00, //
    0x09, 0x05, 0x04, 0x09, 0xe4, 0x00, 0x04, 0x00, 0x00, //
    0x07, 0x25, 0x01, 0x01, 0x00, 0x00, 0x00, //
    0x09, 0x04, 0x02, 0x02, 0x01, 0x01, 0x02, 0x00, 0x05, //
    0x07, 0x24, 0x01, 0x0a, 0x01, 0x01, 0x00, //
    0x0b, 0x24, 0x02, 0x01, 0x02, 0x02, 0x10, 0x01, 0x80, 0xbb, 0x00, //
    0x09, 0x05, 0x04, 0x09, 0xf8, 0x00, 0x04, 0x00, 0x00, //
    0x07, 0x25, 0x01, 0x01, 0x00, 0x00, 0x00, //
    0x09, 0x04, 0x03, 0x00, 0x01, 0x03, 0x00, 0x00, 0x00, //
    0x09, 0x21, 0x11, 0x01, 0x00, 0x01, 0x22, 0x32, 0x00, //
    0x07, 0x05, 0x88, 0x03, 0x10, 0x00, 0x04,
];

#[test]
fn the_uac1_microphone_is_an_audio_function() {
    let function = find_audio_function(&UAC1_MICROPHONE).unwrap();
    assert_eq!(function.version(), AudioVersion::One);
    assert_eq!(function.control_interface(), 0);
    assert_eq!(function.entity(5), Entity::new(0, 5));
    let terminals: Vec<Terminal> = function.terminals().copied().collect();
    assert_eq!(terminals.len(), 5);
    assert_eq!(
        (
            terminals[0].id(),
            terminals[0].kind(),
            terminals[0].terminal_type()
        ),
        (7, TerminalKind::Input, 0x0201)
    );
    assert_eq!(
        (
            terminals[1].id(),
            terminals[1].kind(),
            terminals[1].source()
        ),
        (0x0d, TerminalKind::Output, Some(0x19))
    );
    for feature in function.feature_units() {
        assert!(feature.supports_mute(0), "the master supports mute");
        assert!(feature.supports_volume(1), "each channel supports volume");
    }
    assert_eq!(function.feature_units().count(), 3);
    assert_eq!(function.units().count(), 5);
    let streams: Vec<StreamingAlternate<'_>> = function.streams().copied().collect();
    assert_eq!(streams.len(), 4);
    assert_eq!(
        streams
            .iter()
            .map(|stream| (stream.interface(), stream.alternate_setting()))
            .collect::<Vec<_>>(),
        [(1, 1), (1, 2), (2, 1), (2, 2)]
    );
    assert_eq!(streams[0].channels(), Some(2));
    assert_eq!(
        streams[0].formats().next().map(AudioFormat::sample_rates),
        Some(SampleRates::Discrete(&[0x44, 0xac, 0x00]))
    );
    let endpoint = streams[0].data_endpoint().unwrap();
    assert_eq!(
        (
            endpoint.number_and_direction(),
            endpoint.direction(),
            endpoint.synchronization_type()
        ),
        (0x81, Direction::DeviceToHost, 1)
    );
    assert!(
        endpoint
            .descriptor()
            .is_some_and(|descriptor| descriptor.attributes() & 1 != 0)
    );
}

#[test]
fn the_requests_are_laid_out_as_each_version_says() {
    let frequency = SamplingFrequency::new(48_000);
    let endpoint = SamplingFrequencyTarget::Endpoint(1);
    // Clock source 0x29 of control interface 2: the ID in the high byte of wIndex, the interface
    // in the low byte.
    let clock = SamplingFrequencyTarget::ClockSource(Entity::new(2, 0x29));
    assert_eq!(
        set_sampling_frequency(endpoint).to_le_bytes(),
        [0x22, 0x01, 0, 1, 1, 0, 3, 0]
    );
    assert_eq!(
        get_sampling_frequency(endpoint).to_le_bytes(),
        [0xa2, 0x81, 0, 1, 1, 0, 3, 0]
    );
    assert_eq!(
        set_sampling_frequency(clock).to_le_bytes(),
        [0x21, 0x01, 0, 1, 2, 0x29, 4, 0]
    );
    // Version 2.0 reads with CUR, 0x01, not version 1.0's GET_CUR.
    assert_eq!(
        get_sampling_frequency(clock).to_le_bytes(),
        [0xa1, 0x01, 0, 1, 2, 0x29, 4, 0]
    );
    assert_eq!(frequency.to_version_1_bytes(), Some([0x80, 0xbb, 0x00]));
    assert_eq!(frequency.to_version_2_bytes(), [0x80, 0xbb, 0x00, 0x00]);

    // Feature unit 7 of control interface 3.
    let unit = Entity::new(3, 7);
    for version in [AudioVersion::One, AudioVersion::Two] {
        assert_eq!(
            set_mute(version, unit, 0).to_le_bytes(),
            [0x21, 1, 0, 1, 3, 7, 1, 0]
        );
        assert_eq!(
            set_volume(version, unit, 0).to_le_bytes(),
            [0x21, 0x01, 0, 2, 3, 7, 2, 0]
        );
    }
    assert_eq!(
        get_mute(AudioVersion::One, unit, 1).to_le_bytes(),
        [0xa1, 0x81, 1, 1, 3, 7, 1, 0]
    );
    assert_eq!(
        get_mute(AudioVersion::Two, unit, 1).to_le_bytes(),
        [0xa1, 0x01, 1, 1, 3, 7, 1, 0]
    );
    assert_eq!(
        get_volume(AudioVersion::One, unit, 2).to_le_bytes(),
        [0xa1, 0x81, 2, 2, 3, 7, 2, 0]
    );
    assert_eq!(
        get_volume(AudioVersion::Two, unit, 2).to_le_bytes(),
        [0xa1, 0x01, 2, 2, 3, 7, 2, 0]
    );
}

#[test]
fn a_memory_request_carries_its_direction_and_selector() {
    assert_eq!((SET_MEMORY, GET_MEMORY, MEMORY), (0x05, 0x85, 0x03));
    // Feature unit 7 of control interface 3, at memory offset 0: the offset and the data stage are
    // the caller's, and the document fixes only the direction, the selector and the entity index.
    let unit = Entity::new(3, 7);
    let memory_request = |direction, selector| {
        class_request(
            direction,
            Recipient::Interface,
            selector,
            0,
            unit.request_index(),
            0,
        )
    };

    // Version 1.0 names the direction in the code: SET_MEM writes, GET_MEM reads.
    let set = memory_request(Direction::HostToDevice, SET_MEMORY);
    assert_eq!(set.request_type.direction(), Direction::HostToDevice);
    assert_eq!(
        (set.request, set.request_type.recipient(), set.index),
        (SET_MEMORY, Recipient::Interface, 0x0703)
    );
    assert_eq!(set.to_le_bytes(), [0x21, 0x05, 0, 0, 3, 7, 0, 0]);

    let get = memory_request(Direction::DeviceToHost, GET_MEMORY);
    assert_eq!(get.request_type.direction(), Direction::DeviceToHost);
    assert_eq!(
        (get.request, get.request_type.recipient(), get.index),
        (GET_MEMORY, Recipient::Interface, 0x0703)
    );
    assert_eq!(get.to_le_bytes(), [0xa1, 0x85, 0, 0, 3, 7, 0, 0]);

    // Version 2.0 keeps one code, MEM, and takes the direction from bmRequestType alone.
    let write = memory_request(Direction::HostToDevice, MEMORY);
    assert_eq!(write.request_type.direction(), Direction::HostToDevice);
    assert_eq!(
        (write.request, write.request_type.recipient(), write.index),
        (MEMORY, Recipient::Interface, 0x0703)
    );
    assert_eq!(write.to_le_bytes(), [0x21, 0x03, 0, 0, 3, 7, 0, 0]);

    let read = memory_request(Direction::DeviceToHost, MEMORY);
    assert_eq!(read.request_type.direction(), Direction::DeviceToHost);
    assert_eq!(
        (read.request, read.request_type.recipient(), read.index),
        (MEMORY, Recipient::Interface, 0x0703)
    );
    assert_eq!(read.to_le_bytes(), [0xa1, 0x03, 0, 0, 3, 7, 0, 0]);
}

#[test]
fn an_entity_is_addressed_by_its_id_and_its_interface() {
    let unit = Entity::new(3, 7);
    assert_eq!((unit.interface(), unit.id()), (3, 7));
    assert_eq!(unit.request_index(), 0x0703);
    assert_eq!(
        SamplingFrequencyTarget::Endpoint(1).version(),
        AudioVersion::One
    );
    assert_eq!(
        SamplingFrequencyTarget::ClockSource(unit).version(),
        AudioVersion::Two
    );
}

#[test]
fn the_control_and_terminal_descriptors_read_their_own_fields() {
    let header =
        AudioControlHeader::parse(&[10, 0x24, 1, 0, 1, 0x83, 0, 2, 1, 2], AudioVersion::One)
            .unwrap();
    assert_eq!(
        (
            header.total_length_bytes(),
            header.streaming_interface_numbers()
        ),
        (0x83, &[1, 2][..])
    );
    let header =
        AudioControlHeader::parse(&[9, 0x24, 1, 0, 2, 8, 0x36, 0, 5], AudioVersion::Two).unwrap();
    assert_eq!(
        (
            header.category(),
            header.controls(),
            header.total_length_bytes()
        ),
        (Some(8), Some(5), 0x36)
    );

    let input = InputTerminal::parse(
        &[17, 0x24, 2, 2, 1, 1, 4, 0x28, 2, 3, 0, 0, 0, 0x0b, 5, 0, 6],
        AudioVersion::Two,
    )
    .unwrap();
    assert_eq!(
        (
            input.id(),
            input.terminal_type(),
            input.clock_source(),
            input.channels(),
            input.controls()
        ),
        (2, 0x0101, Some(0x28), 2, Some(5))
    );
    assert_eq!(
        (input.associated_terminal(), input.channel_configuration()),
        (4, 3)
    );
    let output = OutputTerminal::parse(
        &[12, 0x24, 3, 0x14, 1, 3, 6, 2, 0x28, 5, 0, 0],
        AudioVersion::Two,
    )
    .unwrap();
    assert_eq!(
        (
            output.source(),
            output.clock_source(),
            output.associated_terminal(),
            output.controls()
        ),
        (2, Some(0x28), 6, Some(5))
    );
}

#[test]
fn the_unit_descriptors_read_their_own_fields() {
    let feature = FeatureUnit::parse(
        &[13, 0x24, 6, 7, 5, 2, 3, 0, 2, 0, 2, 0, 0],
        AudioVersion::One,
    )
    .unwrap();
    assert_eq!(
        (feature.unit(), feature.source(), feature.channels()),
        (7, 5, 2)
    );
    assert_eq!(feature.channel_control(0), Some(&[3, 0][..]));
    assert!(feature.supports_mute(0));
    assert!(feature.supports_volume(0));
    assert!(!feature.supports_mute(3));

    let mixer = MixerUnit::parse(
        &[13, 0x24, 4, 0x24, 2, 0x0a, 0x23, 2, 3, 0, 0, 0, 0],
        AudioVersion::One,
    )
    .unwrap();
    assert_eq!(
        (mixer.unit(), mixer.sources(), mixer.channels()),
        (0x24, &[0x0a, 0x23][..], 2)
    );
    assert_eq!(mixer.channel_configuration(), 3);
    let selector = SelectorUnit::parse(&[8, 0x24, 5, 9, 1, 7, 3, 0], AudioVersion::Two).unwrap();
    assert_eq!(
        (selector.unit(), selector.sources(), selector.controls()),
        (9, &[7][..], Some(3))
    );
    let clock = ClockSource::parse(&[8, 0x24, 0x0a, 0x29, 3, 7, 4, 9]).unwrap();
    assert_eq!(
        (clock.clock(), clock.attributes(), clock.controls()),
        (0x29, 3, 7)
    );
    assert_eq!(clock.associated_terminal(), 4);
    let other = OtherUnit::parse(&[7, 0x24, PROCESSING_UNIT, 0x33, 0, 0, 0]).unwrap();
    assert_eq!((other.subtype(), other.unit()), (PROCESSING_UNIT, 0x33));
    let selector = ClockSelector::parse(&[8, 0x24, 0x0b, 0x28, 1, 0x29, 3, 8]).unwrap();
    assert_eq!(
        (selector.clock(), selector.sources(), selector.controls()),
        (0x28, &[0x29][..], 3)
    );
}

#[test]
fn the_streaming_descriptors_read_their_own_fields() {
    let general = StreamingGeneral::parse(&[7, 0x24, 1, 0x0d, 1, 2, 0], AudioVersion::One).unwrap();
    assert_eq!(
        (general.terminal_link(), general.format_tag()),
        (0x0d, Some(2))
    );
    let general = StreamingGeneral::parse(
        &[16, 0x24, 1, 2, 5, 2, 3, 0, 0, 0, 2, 3, 0, 0, 0, 0x0b],
        AudioVersion::Two,
    )
    .unwrap();
    assert_eq!(
        (
            general.controls(),
            general.format_type(),
            general.channel_configuration()
        ),
        (Some(5), Some(2), Some(3))
    );
    assert_eq!(
        (
            general.terminal_link(),
            general.formats(),
            general.channels()
        ),
        (2, Some(3), Some(2))
    );

    let format = AudioFormat::parse(
        &[11, 0x24, 2, 1, 2, 2, 16, 1, 0x44, 0xac, 0],
        AudioVersion::One,
    )
    .unwrap();
    assert_eq!(
        (
            format.channels(),
            format.subslot_size_bytes(),
            format.resolution_bits()
        ),
        (Some(2), 2, 16)
    );
    assert_eq!(format.format_type(), FORMAT_TYPE_I);
    assert_eq!(
        format.sample_rates().discrete().collect::<Vec<_>>(),
        [44_100]
    );
    let continuous = AudioFormat::parse(
        &[14, 0x24, 2, 1, 2, 2, 16, 0, 0x44, 0xac, 0, 0x80, 0xbb, 0],
        AudioVersion::One,
    )
    .unwrap();
    assert_eq!(
        continuous.sample_rates(),
        SampleRates::Continuous {
            minimum_hertz: 44_100,
            maximum_hertz: 48_000
        }
    );

    let endpoint =
        StreamingEndpointDescriptor::parse(&[7, 0x25, 1, 0x81, 2, 0, 0], AudioVersion::One)
            .unwrap();
    assert_eq!(
        (
            endpoint.attributes(),
            endpoint.lock_delay_units(),
            endpoint.lock_delay()
        ),
        (0x81, 2, 0)
    );
    let endpoint =
        StreamingEndpointDescriptor::parse(&[8, 0x25, 1, 0, 3, 0, 2, 8], AudioVersion::Two)
            .unwrap();
    assert_eq!(
        (endpoint.controls(), endpoint.lock_delay()),
        (Some(3), 0x0802)
    );
}

#[test]
fn the_descriptors_refuse_what_is_not_theirs() {
    assert_eq!(
        AudioControlHeader::parse(&[9, 0x24, 2], AudioVersion::One),
        Err(DescriptorError::Truncated)
    );
    assert_eq!(
        AudioControlHeader::parse(&[9, 0x25, 1, 0, 2, 8, 0x36, 0, 0], AudioVersion::Two),
        Err(DescriptorError::NotThatDescriptor)
    );
    assert_eq!(
        AudioControlHeader::parse(&[8, 0x24, 1, 0, 1, 0, 0, 2], AudioVersion::One),
        Err(DescriptorError::NotThatDescriptor)
    );
    assert_eq!(
        InputTerminal::parse(&[12, 0x24, 2, 7, 1, 2, 0, 2, 3, 0, 0], AudioVersion::One),
        Err(DescriptorError::Truncated)
    );
    assert_eq!(
        OutputTerminal::parse(&[9, 0x24, 2, 7, 1, 2, 0, 7, 0], AudioVersion::One),
        Err(DescriptorError::NotThatDescriptor)
    );
    assert_eq!(
        FeatureUnit::parse(&[8, 0x24, 6, 7, 5, 0, 1, 0], AudioVersion::One),
        Err(DescriptorError::NotThatDescriptor)
    );
    assert_eq!(
        FeatureUnit::parse(&[7, 0x24, 6, 7, 5, 2, 1, 0], AudioVersion::One),
        Err(DescriptorError::NotThatDescriptor)
    );
    assert_eq!(
        MixerUnit::parse(&[10, 0x24, 4, 7, 2, 1, 2, 2, 0, 0], AudioVersion::One),
        Err(DescriptorError::NotThatDescriptor)
    );
    assert_eq!(
        SelectorUnit::parse(&[7, 0x24, 5, 7, 2, 1, 3], AudioVersion::One),
        Err(DescriptorError::NotThatDescriptor)
    );
    assert_eq!(
        ClockSource::parse(&[7, 0x24, 0x0a, 7, 3, 0, 0]),
        Err(DescriptorError::Truncated)
    );
    assert_eq!(
        ClockSelector::parse(&[8, 0x24, 0x0b, 7, 2, 1, 3, 0]),
        Err(DescriptorError::NotThatDescriptor)
    );
    assert_eq!(
        AudioFormat::parse(&[8, 0x24, 2, 1, 2, 2, 16, 1], AudioVersion::One),
        Err(DescriptorError::NotThatDescriptor)
    );
    assert_eq!(
        AudioFormat::parse(
            &[11, 0x24, 2, 2, 2, 2, 16, 1, 0x44, 0xac, 0],
            AudioVersion::One
        ),
        Err(DescriptorError::NotThatDescriptor)
    );
    assert_eq!(
        AudioFormat::parse(
            &[14, 0x24, 2, 1, 2, 2, 16, 0, 0x80, 0xbb, 0, 0x44, 0xac, 0],
            AudioVersion::One
        ),
        Err(DescriptorError::NotThatDescriptor)
    );
    assert_eq!(
        StreamingEndpointDescriptor::parse(&[7, 0x24, 1, 1, 0, 0, 0], AudioVersion::One),
        Err(DescriptorError::NotThatDescriptor)
    );
}

#[test]
fn a_configuration_that_is_not_an_audio_function_is_refused() {
    assert_eq!(
        find_audio_function(&[9, 2, 9, 0, 0, 1, 0, 0x80, 50]),
        Err(AudioFunctionError::NoAudioFunction)
    );
    assert_eq!(
        find_audio_function(&[
            9, 2, 18, 0, 1, 1, 0, 0x80, 50, //
            9, 4, 0, 0, 0, 1, 1, 0, 0,
        ]),
        Err(AudioFunctionError::NoControlHeader { interface: 0 })
    );
}

#[test]
fn a_malformed_class_descriptor_is_refused() {
    let mut configuration = UAC1_MICROPHONE;
    configuration[18] = 7; // the header claims seven bytes, below its layout
    assert!(matches!(
        find_audio_function(&configuration),
        Err(AudioFunctionError::Descriptor(_))
    ));
}

#[test]
fn the_refusals_print_one_line_each() {
    extern crate std;
    use std::string::ToString;
    assert_eq!(
        AudioFunctionError::NoAudioFunction.to_string(),
        "no audio function in the configuration"
    );
    assert_eq!(
        AudioFunctionError::NoControlHeader { interface: 2 }.to_string(),
        "audio control interface 2 has no header descriptor"
    );
    assert_eq!(
        AudioFunctionError::TooManyDescriptors.to_string(),
        "more audio descriptors than the module holds"
    );
}

/// **Each accessor of `Terminal` answers the field it is named for**, each held at a value of
/// its own.
#[test]
fn the_terminal_accessors_answer_their_fields() {
    let terminal = Terminal {
        id: 10,
        kind: TerminalKind::Output,
        terminal_type: 0x0301,
        associated_terminal: 17,
        channels: Some(24),
        channel_configuration: Some(31),
        source: Some(38),
        clock_source: Some(45),
        controls: Some(52),
    };
    assert_eq!(terminal.id(), 10);
    assert_eq!(terminal.kind(), TerminalKind::Output);
    assert_eq!(terminal.terminal_type(), 0x0301);
    assert_eq!(terminal.associated_terminal(), 17);
    assert_eq!(terminal.channels(), Some(24));
    assert_eq!(terminal.channel_configuration(), Some(31));
    assert_eq!(terminal.source(), Some(38));
    assert_eq!(terminal.clock_source(), Some(45));
    assert_eq!(terminal.controls(), Some(52));
}

/// **Each accessor of `AudioControlHeader` answers its field.**
#[test]
fn the_header_accessors_answer_their_fields() {
    let header = AudioControlHeader {
        version: AudioVersion::Two,
        total_length_bytes: 300,
        collections: &[1, 2],
        category: Some(8),
        controls: Some(0),
    };
    assert_eq!(header.version(), AudioVersion::Two);
    assert_eq!(header.total_length_bytes(), 300);
    assert_eq!(header.streaming_interface_numbers(), &[1, 2]);
    assert_eq!(header.category(), Some(8));
    assert_eq!(header.controls(), Some(0));
}

/// **Each accessor of `FeatureUnit` answers the field it is named for.**
#[test]
fn the_feature_unit_accessors_answer_their_fields() {
    let unit = FeatureUnit {
        unit: 10,
        source: 17,
        control_size_bytes: 2,
        controls: &[1, 0, 2, 0, 3, 0],
        version: AudioVersion::One,
    };
    assert_eq!(unit.unit(), 10);
    assert_eq!(unit.source(), 17);
    assert_eq!(unit.control_size_bytes(), 2);
    assert_eq!(unit.controls(), &[1, 0, 2, 0, 3, 0]);
    assert_eq!(unit.channels(), 2);
    assert_eq!(unit.channel_control(2), Some(&[3, 0][..]));
}

/// **A version 2.0 feature unit reads two bits per control**: mute in bits 1:0 and volume in bits
/// 3:2, settable only at 0b11. Reading version 1.0's one bit per control would take a read-only
/// mute (0b01) as settable and miss a settable volume (0b1100).
#[test]
fn a_version_two_feature_unit_reads_two_bits_per_control() {
    // Master: mute settable, volume settable. Channel 1: mute read-only, volume settable.
    // Channel 2: mute settable, volume read-only.
    let bytes = [
        18, 0x24, 6, 7, 5, 0x0f, 0, 0, 0, 0x0d, 0, 0, 0, 0x07, 0, 0, 0, 0,
    ];
    let unit = FeatureUnit::parse(&bytes, AudioVersion::Two).expect("a feature unit");
    assert_eq!(unit.channels(), 2);
    assert!(unit.supports_mute(0) && unit.supports_volume(0));
    assert!(!unit.supports_mute(1) && unit.supports_volume(1));
    assert!(unit.supports_mute(2) && !unit.supports_volume(2));
    assert!(!unit.supports_mute(3) && !unit.supports_volume(3));
}

/// **A version 2.0 mixer's `bmMixerControls` runs to `bmControls`**: `bLength` is 13 + p + N, with
/// N set by the channel counts rather than the pin count. Two pins of mono input to one output
/// channel need one byte of mix controls, a 16-byte descriptor.
#[test]
fn a_version_two_mixer_reads_its_controls_from_its_length() {
    let bytes = [
        16, 0x24, 4, 0x24, 2, 0x0a, 0x23, 1, 4, 0, 0, 0, 0, 0xc0, 0, 0,
    ];
    let mixer = MixerUnit::parse(&bytes, AudioVersion::Two).expect("a mixer unit");
    assert_eq!(mixer.sources(), &[0x0a, 0x23]);
    assert_eq!(mixer.channels(), 1);
    assert_eq!(mixer.channel_configuration(), 4);
    assert_eq!(mixer.controls(), Some(&[0xc0][..]));
    let mut short = [0; 14];
    short.copy_from_slice(&bytes[..14]);
    short[0] = 14;
    assert_eq!(
        MixerUnit::parse(&short, AudioVersion::Two),
        Err(DescriptorError::NotThatDescriptor),
        "shorter than 13 + p"
    );
}

/// An isochronous endpoint with `bmAttributes` `attributes`.
fn isochronous(number_and_direction: u8, attributes: u8) -> IsochronousEndpoint {
    IsochronousEndpoint {
        number_and_direction,
        attributes,
        maximum_packet_size_bytes: 192,
        interval: 1,
        descriptor: None,
    }
}

/// A streaming alternate setting holding `endpoints`.
fn alternate_with(
    endpoints: [Option<IsochronousEndpoint>; MAXIMUM_ENDPOINTS],
) -> StreamingAlternate<'static> {
    StreamingAlternate {
        interface: 1,
        alternate_setting: 1,
        general: None,
        formats: [None; MAXIMUM_FORMATS],
        endpoints,
    }
}

/// **The data endpoint has a synchronization type and the synch or feedback endpoint has none**,
/// whatever bits 5:4 say. A version 1.0 synch endpoint leaves them 0, which a usage type reading
/// took for a second data endpoint, and a lone implicit feedback data endpoint reads as usage 2.
#[test]
fn the_synchronization_type_tells_data_from_feedback() {
    // Version 1.0: asynchronous data out, then its synch endpoint in, bits 5:4 reserved.
    let synch = alternate_with([Some(isochronous(0x01, 0x05)), Some(isochronous(0x81, 0x01))]);
    assert_eq!(
        synch
            .data_endpoint()
            .map(IsochronousEndpoint::number_and_direction),
        Some(0x01)
    );
    assert_eq!(
        synch
            .feedback_endpoint()
            .map(IsochronousEndpoint::number_and_direction),
        Some(0x81)
    );
    // The same, synch endpoint first.
    let reversed = alternate_with([Some(isochronous(0x81, 0x01)), Some(isochronous(0x01, 0x05))]);
    assert_eq!(
        reversed
            .data_endpoint()
            .map(IsochronousEndpoint::number_and_direction),
        Some(0x01)
    );
    assert_eq!(
        reversed
            .feedback_endpoint()
            .map(IsochronousEndpoint::number_and_direction),
        Some(0x81)
    );
    // An implicit feedback data endpoint alone, and a lone endpoint whose type was left at none.
    let implicit = alternate_with([Some(isochronous(0x82, 0x25)), None]);
    assert_eq!(
        implicit
            .data_endpoint()
            .map(IsochronousEndpoint::number_and_direction),
        Some(0x82)
    );
    assert_eq!(implicit.feedback_endpoint(), None);
    let lone = alternate_with([Some(isochronous(0x02, 0x01)), None]);
    assert_eq!(
        lone.data_endpoint()
            .map(IsochronousEndpoint::number_and_direction),
        Some(0x02)
    );
    assert_eq!(lone.feedback_endpoint(), None);
}

/// **An alternate setting whose format is not Type I is left out, and the rest of the function is
/// still found**, as OpenBSD's `uaudio` skips it. A compressed or Type II setting must not make the
/// function's PCM settings unreachable.
#[test]
fn a_format_other_than_type_one_skips_only_its_alternate_setting() {
    let mut configuration = UAC1_MICROPHONE;
    let format = configuration
        .windows(4)
        .position(|window| window == [11, 0x24, FORMAT_TYPE, FORMAT_TYPE_I])
        .expect("the first format type descriptor");
    configuration[format + 3] = 2;
    let function = find_audio_function(&configuration).expect("the function is still found");
    assert_eq!(
        function
            .streams()
            .map(|stream| (stream.interface(), stream.alternate_setting()))
            .collect::<Vec<_>>(),
        [(1, 2), (2, 1), (2, 2)]
    );
    // The version 2.0 parser refuses a Type II format, whose fields are not where Type I has them.
    assert_eq!(
        AudioFormat::parse(&[6, 0x24, FORMAT_TYPE, 2, 2, 16], AudioVersion::Two),
        Err(DescriptorError::NotThatDescriptor)
    );
}

/// A configuration of value 3 holding `descriptors`, its total length filled in.
fn configuration_of(descriptors: &[&[u8]]) -> Vec<u8> {
    let mut bytes = Vec::from([9, 2, 0, 0, 3, 3, 0, 0x80, 50]);
    for descriptor in descriptors {
        bytes.extend_from_slice(descriptor);
    }
    let total = u16::try_from(bytes.len()).unwrap().to_le_bytes();
    bytes[2] = total[0];
    bytes[3] = total[1];
    bytes
}

/// An interface descriptor with one endpoint.
const fn interface(number: u8, alternate_setting: u8, class: (u8, u8, u8)) -> [u8; 9] {
    [
        9,
        4,
        number,
        alternate_setting,
        1,
        class.0,
        class.1,
        class.2,
        0,
    ]
}

/// A version 1.0 control header that collects no interface.
const HEADER: [u8; 8] = [8, 0x24, AUDIO_CONTROL_HEADER, 0, 1, 8, 0, 0];

/// An asynchronous isochronous endpoint of 192 bytes.
const fn isochronous_endpoint(number_and_direction: u8) -> [u8; 7] {
    [7, 5, number_and_direction, 0x05, 0xc0, 0, 1]
}

/// A version 1.0 selector unit with ID `id` and one input pin.
const fn selector(id: u8) -> [u8; 7] {
    [7, 0x24, SELECTOR_UNIT, id, 1, 7, 0]
}

const CONTROL: (u8, u8, u8) = (CLASS_AUDIO, SUBCLASS_AUDIO_CONTROL, 0);
const STREAMING: (u8, u8, u8) = (CLASS_AUDIO, SUBCLASS_AUDIO_STREAMING, 0);
const VENDOR_STREAMING: (u8, u8, u8) = (0xff, SUBCLASS_AUDIO_STREAMING, 0);

/// The interface and alternate setting of each stream of the function in `configuration`.
fn streams_of(configuration: &[u8]) -> Vec<(u8, u8)> {
    find_audio_function(configuration)
        .expect("the function is found")
        .streams()
        .map(|stream| (stream.interface(), stream.alternate_setting()))
        .collect()
}

/// **A stream is an audio streaming interface at a nonzero alternate setting, and it holds only
/// isochronous endpoints**: setting 0 is the zero-bandwidth setting even with an endpoint, a
/// vendor interface of subclass 2 is not audio, and a setting with no format descriptor is still
/// a stream.
#[test]
fn a_stream_is_an_audio_streaming_interface_at_a_nonzero_setting() {
    let configuration = configuration_of(&[
        &interface(0, 0, CONTROL),
        &HEADER,
        &interface(1, 0, STREAMING),
        &isochronous_endpoint(0x83),
        &interface(1, 1, STREAMING),
        &isochronous_endpoint(0x81),
        &[7, 5, 0x82, 0x03, 8, 0, 4],
        &[7, 5, 0x84, 0x05, 0, 0, 1],
        &interface(2, 1, VENDOR_STREAMING),
        &isochronous_endpoint(0x85),
    ]);
    let function = find_audio_function(&configuration).expect("the function is found");
    assert_eq!(function.configuration_value(), 3);
    assert_eq!(streams_of(&configuration), [(1, 1)]);
    let stream = function.streams().next().expect("one stream");
    assert_eq!(
        stream
            .endpoints()
            .map(IsochronousEndpoint::number_and_direction)
            .collect::<Vec<_>>(),
        [0x81]
    );
}

/// **The control interface is the first of class 1 and subclass 1 at setting 0, and only its
/// setting 0 carries the topology**: a vendor interface of subclass 1 before it and a second
/// control interface after it are not taken, and a class-specific descriptor after another
/// interface or after setting 1 is not read.
#[test]
fn only_the_control_interface_at_setting_zero_carries_the_topology() {
    let configuration = configuration_of(&[
        &interface(0, 0, (0xff, SUBCLASS_AUDIO_CONTROL, 0)),
        &interface(1, 0, CONTROL),
        &HEADER,
        &selector(9),
        &interface(1, 1, CONTROL),
        &selector(0x0a),
        &interface(2, 0, (0xff, 0, 0)),
        &selector(0x0b),
        &interface(3, 0, CONTROL),
        &HEADER,
        &selector(0x0c),
    ]);
    let function = find_audio_function(&configuration).expect("the function is found");
    assert_eq!(function.control_interface(), 1);
    assert_eq!(
        function
            .units()
            .filter_map(|unit| match unit {
                AudioControlDescriptor::SelectorUnit(selector) => Some(selector.unit()),
                _ => None,
            })
            .collect::<Vec<_>>(),
        [9]
    );
}

/// **An IAD of class 1 bounds the function, and nothing else does**: an IAD of another class, and
/// a descriptor of another type laid out like one, leave every streaming interface in.
#[test]
fn only_an_audio_interface_association_bounds_the_function() {
    let streams: [&[u8]; 4] = [
        &interface(1, 1, STREAMING),
        &isochronous_endpoint(0x81),
        &interface(2, 1, STREAMING),
        &isochronous_endpoint(0x82),
    ];
    let function = |first: &[u8]| {
        let control = interface(0, 0, CONTROL);
        let mut descriptors: Vec<&[u8]> = Vec::from([first, &control, &HEADER]);
        descriptors.extend_from_slice(&streams);
        configuration_of(&descriptors)
    };
    let association = [8, INTERFACE_ASSOCIATION, 0, 2, CLASS_AUDIO, 1, 0, 0];
    assert_eq!(streams_of(&function(&association)), [(1, 1)]);
    let video = [8, INTERFACE_ASSOCIATION, 0, 2, 0x0e, 1, 0, 0];
    assert_eq!(streams_of(&function(&video)), [(1, 1), (2, 1)]);
    let lookalike = [8, 0x30, 1, 1, CLASS_AUDIO, 1, 0, 0];
    assert_eq!(streams_of(&function(&lookalike)), [(1, 1), (2, 1)]);
}

/// **An association's range, else the header's collection, else everything**: the range is
/// `first` up to but not including `first + count`, a count of 0 bounds nothing, and an empty
/// collection bounds nothing either.
#[test]
fn an_interface_is_in_the_association_its_bounds_name() {
    assert!(is_in_association(1, Some((1, 2)), &[]));
    assert!(is_in_association(2, Some((1, 2)), &[9]));
    assert!(!is_in_association(3, Some((1, 2)), &[]));
    assert!(!is_in_association(0, Some((1, 2)), &[]));
    assert!(!is_in_association(5, Some((1, 2)), &[]));
    assert!(is_in_association(1, Some((1, 0)), &[]));
    assert!(is_in_association(4, None, &[]));
    assert!(is_in_association(2, None, &[1, 2]));
    assert!(!is_in_association(3, None, &[1, 2]));
}

/// **Each accessor of an endpoint and a stream answers its own field.**
#[test]
fn the_endpoint_and_stream_accessors_answer_their_fields() {
    let endpoint = IsochronousEndpoint {
        number_and_direction: 0x85,
        attributes: 0x25,
        maximum_packet_size_bytes: 192,
        interval: 4,
        descriptor: None,
    };
    assert_eq!(
        (
            endpoint.number(),
            endpoint.direction(),
            endpoint.attributes(),
            endpoint.interval(),
            endpoint.usage_type()
        ),
        (5, Direction::DeviceToHost, 0x25, 4, 2)
    );
    assert_eq!(isochronous(0x05, 0x01).direction(), Direction::HostToDevice);

    let general = StreamingGeneral::parse(
        &[16, 0x24, 1, 2, 0, 1, 1, 0, 0, 0, 2, 3, 0, 0, 0, 0x0b],
        AudioVersion::Two,
    )
    .unwrap();
    let mut stream = alternate_with([None; MAXIMUM_ENDPOINTS]);
    assert_eq!(
        (stream.terminal_link(), stream.channel_configuration()),
        (None, None)
    );
    stream.general = Some(general);
    assert_eq!(
        (
            stream.general_descriptor(),
            stream.terminal_link(),
            stream.channel_configuration()
        ),
        (Some(general), Some(2), Some(3))
    );
    assert_eq!(Volume::new(-300).raw(), -300);
    assert_eq!(
        SamplingFrequency::new(MAXIMUM_VERSION_1_SAMPLING_FREQUENCY_HERTZ).to_version_1_bytes(),
        Some([0xff, 0xff, 0xff])
    );
}

/// **Each parser refuses a descriptor one byte short of its layout, accepts one at its exact
/// length, and reads a rate's third byte.**
#[test]
fn the_parsers_hold_their_layouts_to_the_byte() {
    let refused = Some(DescriptorError::NotThatDescriptor);
    // Version 1.0 feature units with a control size of 0 and with controls that are not whole
    // controls, and a version 2.0 one whose controls are not whole 4-byte words.
    assert_eq!(
        FeatureUnit::parse(&[9, 0x24, 6, 7, 5, 0, 3, 0, 0], AudioVersion::One).err(),
        refused
    );
    assert_eq!(
        FeatureUnit::parse(&[10, 0x24, 6, 7, 5, 2, 1, 2, 3, 0], AudioVersion::One).err(),
        refused
    );
    assert_eq!(
        FeatureUnit::parse(&[12, 0x24, 6, 7, 5, 1, 2, 3, 4, 5, 6, 0], AudioVersion::Two).err(),
        refused
    );
    // A version 2.0 mixer unit of 13 + p bytes, with no mixer controls.
    let mixer = [14, 0x24, 4, 0x24, 1, 0x0a, 2, 3, 0, 0, 0, 0, 0, 0];
    assert!(MixerUnit::parse(&mixer, AudioVersion::Two).is_ok());
    // Selector units and a clock selector of one pin, each a byte short.
    assert_eq!(
        SelectorUnit::parse(&[6, 0x24, 5, 9, 1, 7], AudioVersion::One).err(),
        refused
    );
    assert_eq!(
        SelectorUnit::parse(&[7, 0x24, 5, 9, 1, 7, 0], AudioVersion::Two).err(),
        refused
    );
    assert_eq!(
        ClockSelector::parse(&[7, 0x24, 0x0b, 0x28, 1, 0x29, 3]).err(),
        refused
    );
    // A continuous range a byte short, a two-rate list a byte short, and a range of one rate.
    let short_range = [13, 0x24, 2, 1, 2, 2, 16, 0, 0x44, 0xac, 0, 0x80, 0xbb];
    assert_eq!(
        AudioFormat::parse(&short_range, AudioVersion::One).err(),
        refused
    );
    let short_list = [13, 0x24, 2, 1, 2, 2, 16, 2, 0x44, 0xac, 0, 0x80, 0xbb];
    assert_eq!(
        AudioFormat::parse(&short_list, AudioVersion::One).err(),
        refused
    );
    let one_rate = [14, 0x24, 2, 1, 2, 2, 16, 0, 0, 0xee, 2, 0, 0xee, 2];
    assert_eq!(
        AudioFormat::parse(&one_rate, AudioVersion::One).map(|format| format.sample_rates()),
        Ok(SampleRates::Continuous {
            minimum_hertz: 192_000,
            maximum_hertz: 192_000
        })
    );
    let high_rate = [11, 0x24, 2, 1, 2, 2, 16, 1, 0, 0xee, 2];
    assert_eq!(
        AudioFormat::parse(&high_rate, AudioVersion::One)
            .unwrap()
            .sample_rates()
            .discrete()
            .collect::<Vec<_>>(),
        [192_000]
    );
    // Bytes past bLength are the next descriptor's, and a bLength past the bytes is truncated.
    let clock = [8, 0x24, 0x0a, 0x29, 3, 7, 0, 9, 0xff];
    assert_eq!(
        ClockSource::parse(&clock).map(|clock| clock.clock()),
        Ok(0x29)
    );
    assert_eq!(
        ClockSource::parse(&clock[..7]).map(|clock| clock.clock()),
        Err(DescriptorError::Truncated)
    );
}
