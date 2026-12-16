//! Tests of the USB 3 hub descriptor: its capabilities word, its carried reserved bytes and its
//! port-count limit.
//!
//! These sit beside `tests.rs`, which holds the hub module's shared checks and stands at the
//! 2,000-line cap, as `plan_tests.rs` is declared beside it.

use core::num::NonZeroU8;

use super::*;

/// The USB 3 hub descriptor with `characteristics` in `wHubCharacteristics`, `latency` in
/// `bHubHdrDecLat` and `ports` in `bNbrPorts`.
fn descriptor_with(characteristics: u16, latency: u8, ports: u8) -> SuperSpeedHubDescriptor {
    let [low, high] = characteristics.to_le_bytes();
    SuperSpeedHubDescriptor::parse(&[12, 0x2a, ports, low, high, 0, 0, latency, 0, 0, 0, 0])
        .unwrap()
}

#[test]
fn the_super_speed_characteristics_fields_read_each_value() {
    let with = |characteristics: u16| {
        let [low, high] = characteristics.to_le_bytes();
        SuperSpeedHubDescriptor::parse(&[12, 0x2a, 4, low, high, 0, 0, 0, 0, 0, 0, 0]).unwrap()
    };
    assert_eq!(
        with(0).power_switching(),
        Some(SuperSpeedPowerSwitching::Ganged)
    );
    assert_eq!(
        with(1).power_switching(),
        Some(SuperSpeedPowerSwitching::Individual)
    );
    assert_eq!(with(2).power_switching(), None);
    assert_eq!(with(3).power_switching(), None);
    assert!(!with(0).is_compound_device());
    assert!(with(0x4).is_compound_device());
    assert_eq!(
        with(0).over_current_protection(),
        OverCurrentProtection::Global
    );
    assert_eq!(
        with(0x08).over_current_protection(),
        OverCurrentProtection::Individual
    );
    assert_eq!(
        with(0x10).over_current_protection(),
        OverCurrentProtection::None
    );
    assert_eq!(
        with(0x18).over_current_protection(),
        OverCurrentProtection::None
    );
    // Bits 15:5 are reserved in the USB 3 descriptor, and read back as sent.
    assert_eq!(with(0x80).characteristics(), 0x80);
}

#[test]
fn the_super_speed_capabilities_word_carries_reserved_bits_as_sent() {
    for characteristics in [0x0020, 0x8000, 0xffe0] {
        let hub = descriptor_with(characteristics, 0, 4);
        assert_eq!(hub.characteristics(), characteristics);
    }
}

#[test]
fn the_super_speed_header_decode_latency_carries_reserved_values_as_sent() {
    for latency in [0x0a, 0x0b, 0xff] {
        let hub = descriptor_with(0, latency, 4);
        assert_eq!(hub.header_decode_latency_code(), latency);
    }
}

#[test]
fn the_super_speed_port_count_accepts_fifteen_and_refuses_past_fifteen() {
    assert_eq!(descriptor_with(0, 0, 15).ports(), 15);
    for ports in 16..=255 {
        let [low, high] = 0u16.to_le_bytes();
        let parsed =
            SuperSpeedHubDescriptor::parse(&[12, 0x2a, ports, low, high, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(
            parsed,
            Err(HubError::SuperSpeedPortsPastMaximum { ports }),
            "{ports}"
        );
    }
}

#[test]
fn the_captured_super_speed_hub_descriptor_still_reads_as_it_did() {
    let hub =
        SuperSpeedHubDescriptor::parse(&super::tests::CAPTURED_SUPER_SPEED_HUB_DESCRIPTOR).unwrap();
    assert_eq!(hub.characteristics(), 0x0009);
    assert_eq!(
        hub.power_switching(),
        Some(SuperSpeedPowerSwitching::Individual)
    );
    assert_eq!(hub.header_decode_latency_code(), 2);
    assert_eq!(hub.header_decode_latency_nanoseconds(), 200);
}

#[test]
fn the_super_speed_power_on_iterator_names_every_port_once() {
    for ports in 1..=15u8 {
        let hub = descriptor_with(0, 0, ports);
        let mut count = 0u8;
        for packet in power_on_all_super_speed_ports(&hub) {
            count += 1;
            assert_eq!(
                packet.to_le_bytes(),
                [0x23, 3, 8, 0, count, 0, 0, 0],
                "{ports} ports, port {count}"
            );
        }
        assert_eq!(count, ports, "{ports}");
    }
}

#[test]
fn only_the_link_states_the_request_can_set_are_built() {
    let port = NonZeroU8::new(2).unwrap();
    for (state, code) in [
        (LinkState::U0, 0),
        (LinkState::U1, 1),
        (LinkState::U2, 2),
        (LinkState::U3, 3),
        (LinkState::Disabled, 4),
        (LinkState::ReceiveDetect, 5),
        (LinkState::ComplianceMode, 10),
    ] {
        let packet = set_port_link_state(port, state).unwrap();
        assert_eq!(
            packet.to_le_bytes(),
            [0x23, 3, 5, 0, 2, code, 0, 0],
            "{state:?}"
        );
    }
    for state in [
        LinkState::Inactive,
        LinkState::Polling,
        LinkState::Recovery,
        LinkState::HotReset,
        LinkState::Loopback,
    ] {
        assert_eq!(set_port_link_state(port, state), None, "{state:?}");
    }
}
