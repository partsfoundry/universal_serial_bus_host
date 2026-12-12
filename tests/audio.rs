//! The two audio functions in `tests/fixtures`, one per version of the class.
//!
//! `tests/fixtures/README.md` describes the bench session's ten devices, named by vendor and
//! product. The microphone of that set is a version 1.0 function, and its configuration is read from its
//! directory. The version 2.0 device is kept under `tests/fixtures/audio`, because it was read from a
//! published enumeration instead of the bench and has no Linux capture to compare.

use std::fs;
use std::path::{Path, PathBuf};

use universal_serial_bus_host::audio::{
    AudioVersion, SampleRates, TerminalKind, find_audio_function,
};

fn fixture(path: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(path);
    fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn audio_directory() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/audio")
}

#[test]
#[cfg_attr(miri, ignore = "reads fixture files, which Miri's isolation refuses")]
fn the_uac1_microphone_is_a_whole_audio_function() {
    let configuration = fixture("046d-0ab7/configuration.bin");
    let function = find_audio_function(&configuration).expect("a version 1.0 audio function");

    assert_eq!(function.version(), AudioVersion::One);
    assert_eq!(function.control_interface(), 0);
    assert_eq!(function.terminals().count(), 5);
    assert_eq!(function.feature_units().count(), 3);
    assert_eq!(function.streams().count(), 4);

    let terminals: Vec<_> = function.terminals().collect();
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
            terminals[1].terminal_type()
        ),
        (0x0d, TerminalKind::Output, 0x0101)
    );
    assert!(
        function
            .feature_units()
            .all(|unit| unit.supports_mute(0) && unit.supports_volume(1))
    );

    let stream = function.streams().next().expect("a stream");
    assert_eq!((stream.interface(), stream.alternate_setting()), (1, 1));
    assert_eq!(stream.channels(), Some(2));
    assert_eq!(
        stream.formats().next().map(|format| format.sample_rates()),
        Some(SampleRates::Discrete(&[0x44, 0xac, 0x00]))
    );
    let endpoint = stream.data_endpoint().expect("a data endpoint");
    assert_eq!(
        (
            endpoint.number_and_direction(),
            endpoint.maximum_packet_size_bytes()
        ),
        (0x81, 228)
    );
}

#[test]
#[cfg_attr(miri, ignore = "reads fixture files, which Miri's isolation refuses")]
fn the_uac2_converter_is_a_whole_audio_function() {
    let configuration = fs::read(audio_directory().join("152a-85dd/configuration.bin"))
        .expect("the version 2.0 configuration");
    let function = find_audio_function(&configuration).expect("a version 2.0 audio function");

    assert_eq!(function.version(), AudioVersion::Two);
    assert_eq!(function.control_interface(), 0);
    assert_eq!(
        function.header().map(|header| header.category()),
        Some(Some(8))
    );

    let terminals: Vec<_> = function.terminals().collect();
    assert_eq!(terminals.len(), 2);
    assert_eq!(
        (
            terminals[0].id(),
            terminals[0].kind(),
            terminals[0].terminal_type()
        ),
        (2, TerminalKind::Input, 0x0101)
    );
    assert_eq!(terminals[0].clock_source(), Some(0x28));
    assert_eq!(
        (
            terminals[1].id(),
            terminals[1].kind(),
            terminals[1].source()
        ),
        (0x14, TerminalKind::Output, Some(2))
    );

    let clocks: Vec<_> = function.clock_sources().collect();
    assert_eq!(clocks.len(), 1);
    assert_eq!(
        (
            clocks[0].clock(),
            clocks[0].attributes(),
            clocks[0].controls()
        ),
        (0x29, 3, 7)
    );
    let selectors: Vec<_> = function.clock_selectors().collect();
    assert_eq!(selectors.len(), 1);
    assert_eq!(
        (selectors[0].clock(), selectors[0].sources()),
        (0x28, &[0x29][..])
    );

    let streams: Vec<_> = function.streams().collect();
    assert_eq!(streams.len(), 3);
    assert_eq!(
        streams
            .iter()
            .map(|stream| stream.alternate_setting())
            .collect::<Vec<_>>(),
        [1, 2, 3]
    );
    for stream in &streams {
        assert_eq!(stream.interface(), 1);
        assert_eq!(stream.channels(), Some(2));
        assert_eq!(stream.endpoints().count(), 2, "data and feedback");
        let data = stream.data_endpoint().expect("a data endpoint");
        assert_eq!(
            (
                data.number_and_direction(),
                data.maximum_packet_size_bytes()
            ),
            (0x01, 776)
        );
        let feedback = stream.feedback_endpoint().expect("a feedback endpoint");
        assert_eq!(feedback.number_and_direction(), 0x81);
        assert_eq!(feedback.usage_type(), 1);
    }
    assert_eq!(
        streams[0]
            .formats()
            .next()
            .map(|format| (format.subslot_size_bytes(), format.resolution_bits())),
        Some((4, 32))
    );
    assert_eq!(
        streams[1]
            .formats()
            .next()
            .map(|format| format.resolution_bits()),
        Some(24)
    );
    assert_eq!(
        streams[2]
            .formats()
            .next()
            .map(|format| format.resolution_bits()),
        Some(32)
    );
}
