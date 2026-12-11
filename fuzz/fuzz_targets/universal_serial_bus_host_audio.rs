//! Fuzz the audio class descriptors with whatever a device chose to send.
//!
//! The input is one byte string. Every descriptor parser reads it in both versions of the class,
//! and `find_audio_function` reads it as a configuration. The Kani harnesses prove each parser
//! total up to its own bound and in one shape; a real audio function is longer and composite,
//! with terminals, units, several alternate settings and, for version 2.0, a clock topology, which is
//! what this reaches (fuzz/README.md).

#![no_main]

use libfuzzer_sys::fuzz_target;
use universal_serial_bus_host::audio::{
    AudioControlHeader, AudioFormat, AudioVersion, ClockSelector, ClockSource, FeatureUnit,
    InputTerminal, MixerUnit, OutputTerminal, SelectorUnit, StreamingEndpointDescriptor,
    StreamingGeneral, find_audio_function,
};

fuzz_target!(|data: &[u8]| {
    for version in [AudioVersion::One, AudioVersion::Two] {
        let _ = AudioControlHeader::parse(data, version);
        let _ = InputTerminal::parse(data, version);
        let _ = OutputTerminal::parse(data, version);
        let _ = FeatureUnit::parse(data, version);
        let _ = MixerUnit::parse(data, version);
        let _ = SelectorUnit::parse(data, version);
        let _ = StreamingGeneral::parse(data, version);
        let _ = AudioFormat::parse(data, version);
        let _ = StreamingEndpointDescriptor::parse(data, version);
    }
    let _ = ClockSource::parse(data);
    let _ = ClockSelector::parse(data);

    match_audio(data);
    // A walk refuses a string shorter than its `wTotalLength`, so read it a second time with that
    // field set to the string's length, which reaches the function match on every input.
    if data.len() >= 4 {
        let mut whole = data.to_vec();
        let total = u16::try_from(whole.len()).unwrap_or(u16::MAX);
        whole[2..4].copy_from_slice(&total.to_le_bytes());
        match_audio(&whole);
    }
});

/// What the match promises: every endpoint it yields is isochronous, numbered above zero, with
/// packets of at least a byte, and every format's discrete rates tile its bytes.
fn match_audio(data: &[u8]) {
    let Ok(function) = find_audio_function(data) else {
        return;
    };
    for stream in function.streams() {
        assert!(
            stream.alternate_setting() != 0,
            "a nonzero alternate setting"
        );
        for endpoint in stream.endpoints() {
            assert!(endpoint.attributes() & 0x03 == 0x01, "isochronous");
            assert!(endpoint.number() != 0, "not endpoint zero");
            assert!(
                endpoint.maximum_packet_size_bytes() != 0,
                "a packet of a byte or more"
            );
        }
        for format in stream.formats() {
            let _ = format.sample_rates().discrete().count();
        }
    }
    for unit in function.feature_units() {
        for channel in 0..=unit.channels() {
            let _ = unit.supports_mute(channel as u8);
            let _ = unit.supports_volume(channel as u8);
        }
    }
}
