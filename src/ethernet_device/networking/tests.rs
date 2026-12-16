//! The tests of the station address reader, over string descriptors this file builds: an ECM
//! device's address string is not among the transcribed fixtures.

use super::*;
use crate::ethernet_device::{
    ConnectionSpeedChange, NetworkConnection, Notification, find_ethernet_device,
};

extern crate std;
use std::string::ToString;

/// A Huawei E3372 long-term evolution (LTE) modem in its ECM mode, whose `iMACAddress` is the
/// index 7, transcribed field by field from an `lsusb -v` listing of `tests/fixtures/transcribed`.
const HUAWEI_E3372_ECM: &[u8; 94] =
    include_bytes!("../../../tests/fixtures/transcribed/12d1-14dc/configuration.bin");

/// Which byte of the transcribed E3372 configuration holds `iMACAddress`: byte 31, the fourth byte
/// of the Ethernet networking functional descriptor at byte 28.
const MAC_ADDRESS_STRING_INDEX_BYTE: usize = 31;

/// A string descriptor holding `text` as UTF-16 code units, and its `bLength`.
fn descriptor_of(text: &str) -> ([u8; 64], usize) {
    let units: [u16; 32] = {
        let mut units = [0u16; 32];
        for (index, unit) in text.encode_utf16().enumerate() {
            units[index] = unit;
        }
        units
    };
    descriptor_of_code_units(&units[..text.encode_utf16().count()])
}

/// A string descriptor holding `units` as they are, and its `bLength`.
fn descriptor_of_code_units(units: &[u16]) -> ([u8; 64], usize) {
    let mut bytes = [0u8; 64];
    let mut length = 2;
    for unit in units {
        let [low, high] = unit.to_le_bytes();
        bytes[length] = low;
        bytes[length + 1] = high;
        length += 2;
    }
    bytes[0] = length as u8;
    bytes[1] = 3;
    (bytes, length)
}

/// The address `text` names, or the refusal.
fn parsed(text: &str) -> Result<StationMacAddress, StationMacAddressError> {
    let (bytes, length) = descriptor_of(text);
    StationMacAddress::parse(&StringDescriptor::parse(&bytes[..length]).unwrap())
}

/// The address `units` name, or the refusal.
fn parsed_code_units(units: &[u16]) -> Result<StationMacAddress, StationMacAddressError> {
    let (bytes, length) = descriptor_of_code_units(units);
    StationMacAddress::parse(&StringDescriptor::parse(&bytes[..length]).unwrap())
}

#[test]
fn the_station_mac_address_reader_accepts_twelve_hexadecimal_digits() {
    assert_eq!(
        parsed("001A2B3C4D5E"),
        Ok(StationMacAddress([0x00, 0x1a, 0x2b, 0x3c, 0x4d, 0x5e]))
    );
    assert_eq!(
        parsed("001a2b3c4d5e"),
        Ok(StationMacAddress([0x00, 0x1a, 0x2b, 0x3c, 0x4d, 0x5e]))
    );
    assert_eq!(
        parsed("aAbBcCdDeEfF"),
        Ok(StationMacAddress([0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff]))
    );

    // Each count is the code units the string holds, read before any digit.
    for (text, code_units) in [
        ("", 0),
        ("001A2B3C4D5", 11),
        ("001A-2B3C4D5E", 13),
        ("001A2B3C4D5E7F", 14),
        ("00:1A:2B:3C:4D:5E", 17),
    ] {
        assert_eq!(
            parsed(text),
            Err(StationMacAddressError::WrongLength { code_units }),
            "{text}"
        );
    }

    // Each index is the first code unit that is not a hexadecimal digit.
    for (text, code_unit_index) in [
        ("0x1A2B3C4D5E", 1),
        ("00:1A2B3C4D5", 2),
        ("001A-2B3C4D5", 4),
        ("001A2B3C4D5G", 11),
        ("001A2B3C4D5 ", 11),
    ] {
        assert_eq!(
            parsed(text),
            Err(StationMacAddressError::NotHexadecimal { code_unit_index }),
            "{text}"
        );
    }

    // A surrogate pair is two code units and reports the index of its high half; an unpaired
    // surrogate reports its own index. Neither is a refusal of another kind.
    let mut with_unpaired = [0u16; 12];
    for (index, unit) in "001A2B3C4D".encode_utf16().enumerate() {
        with_unpaired[index] = unit;
    }
    with_unpaired[10] = 0xd800;
    with_unpaired[11] = 0x0030;
    assert_eq!(
        parsed_code_units(&with_unpaired),
        Err(StationMacAddressError::NotHexadecimal {
            code_unit_index: 10
        })
    );
    let mut with_pair = [0x0030u16; 12];
    with_pair[10] = 0xd83d;
    with_pair[11] = 0xde00;
    assert_eq!(
        parsed_code_units(&with_pair),
        Err(StationMacAddressError::NotHexadecimal {
            code_unit_index: 10
        })
    );
}

#[test]
fn a_device_that_names_no_mac_address_string_is_refused() {
    let ethernet = find_ethernet_device(HUAWEI_E3372_ECM).unwrap();
    assert_eq!(ethernet.mac_address_string_index(), 7);
    let (bytes, length) = descriptor_of("001A2B3C4D5E");
    let descriptor = StringDescriptor::parse(&bytes[..length]).unwrap();
    assert_eq!(
        ethernet.station_mac_address(&descriptor),
        Ok(StationMacAddress([0x00, 0x1a, 0x2b, 0x3c, 0x4d, 0x5e]))
    );

    let mut unnamed = *HUAWEI_E3372_ECM;
    unnamed[MAC_ADDRESS_STRING_INDEX_BYTE] = 0;
    let ethernet = find_ethernet_device(&unnamed).unwrap();
    assert_eq!(ethernet.mac_address_string_index(), 0);
    assert_eq!(
        ethernet.station_mac_address(&descriptor),
        Err(StationMacAddressError::NoMacAddressString)
    );
}

#[test]
fn the_group_and_broadcast_answers() {
    let group = parsed("030000000001").unwrap();
    assert!(group.is_group_mac_address());
    assert!(!group.is_broadcast());

    let individual = parsed("001a2b3c4d5e").unwrap();
    assert!(!individual.is_group_mac_address());
    assert!(!individual.is_broadcast());

    let broadcast = parsed("ffffffffffff").unwrap();
    assert!(broadcast.is_group_mac_address());
    assert!(broadcast.is_broadcast());
}

#[test]
fn one_octet_short_of_all_ones_is_not_broadcast() {
    // Every octet is compared with 0xff, so a single octet that is not 0xff has to answer false.
    // One case per octet rather than one, because a mutant that turns a single `&&` into `||`
    // hides behind the conjuncts after it and is only reached by the octet that sits before it.
    let nearby = [
        "00ffffffffff",
        "ff00ffffffff",
        "ffff00ffffff",
        "ffffff00ffff",
        "ffffffff00ff",
        "ffffffffff00",
    ];
    for candidate in nearby {
        let parsed = parsed(candidate).unwrap();
        assert!(
            !parsed.is_broadcast(),
            "{candidate} is not the broadcast address"
        );
    }
}

#[test]
fn the_station_mac_address_and_its_refusals_read_as_text() {
    assert_eq!(parsed("001A2B3C4D5E").unwrap().to_string(), "001a2b3c4d5e");
    assert_eq!(
        StationMacAddressError::WrongLength { code_units: 11 }.to_string(),
        "a station address string of 11 code units, not 12"
    );
    assert_eq!(
        StationMacAddressError::NotHexadecimal { code_unit_index: 4 }.to_string(),
        "code unit 4 is not a hexadecimal digit"
    );
    assert_eq!(
        StationMacAddressError::NoMacAddressString.to_string(),
        "the device names no address string"
    );
}

/// A `NETWORK_CONNECTION` notification, on interface 0, reporting `connected`.
fn network_connection(connected: bool) -> Notification {
    let value = u8::from(connected);
    Notification::NetworkConnection(
        NetworkConnection::parse(&[0xa1, 0x00, value, 0, 0, 0, 0, 0]).unwrap(),
    )
}

/// A `CONNECTION_SPEED_CHANGE` notification, on interface 0, reporting both rates.
fn connection_speed_change(downlink: u32, uplink: u32) -> Notification {
    let mut bytes = [0xa1, 0x2a, 0, 0, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    bytes[8..12].copy_from_slice(&downlink.to_le_bytes());
    bytes[12..16].copy_from_slice(&uplink.to_le_bytes());
    Notification::ConnectionSpeedChange(ConnectionSpeedChange::parse(&bytes).unwrap())
}

#[test]
fn a_network_connection_sets_the_connection_and_a_disconnect_clears_the_rates() {
    let mut link = EthernetLink::disconnected();
    link.apply(network_connection(true));
    assert!(link.is_connected());
    link.apply(connection_speed_change(100_000_000, 10_000_000));
    assert_eq!(link.downlink_bits_per_second(), Some(100_000_000));
    assert_eq!(link.uplink_bits_per_second(), Some(10_000_000));
    // A second connected notification leaves the rates alone.
    link.apply(network_connection(true));
    assert_eq!(link.downlink_bits_per_second(), Some(100_000_000));
    assert_eq!(link.uplink_bits_per_second(), Some(10_000_000));
    link.apply(network_connection(false));
    assert!(!link.is_connected());
    assert_eq!(link.downlink_bits_per_second(), None);
    assert_eq!(link.uplink_bits_per_second(), None);
}

#[test]
fn a_connection_speed_change_sets_both_rates_and_never_changes_the_connection() {
    let mut connected = EthernetLink::disconnected();
    connected.apply(network_connection(true));
    connected.apply(connection_speed_change(100_000_000, 10_000_000));
    assert!(connected.is_connected());
    assert_eq!(connected.downlink_bits_per_second(), Some(100_000_000));
    assert_eq!(connected.uplink_bits_per_second(), Some(10_000_000));

    // A speed change while disconnected sets the rates and keeps the link disconnected.
    let mut disconnected = EthernetLink::disconnected();
    disconnected.apply(connection_speed_change(1_000, 2_000));
    assert!(!disconnected.is_connected());
    assert_eq!(disconnected.downlink_bits_per_second(), Some(1_000));
    assert_eq!(disconnected.uplink_bits_per_second(), Some(2_000));

    // Each direction is read from its own field.
    connected.apply(connection_speed_change(1_000, 2_000));
    assert_eq!(connected.downlink_bits_per_second(), Some(1_000));
    assert_eq!(connected.uplink_bits_per_second(), Some(2_000));
}

#[test]
fn a_zero_rate_is_a_known_zero_and_no_speed_change_is_none() {
    let mut link = EthernetLink::disconnected();
    link.apply(connection_speed_change(0, 0));
    assert_eq!(link.downlink_bits_per_second(), Some(0));
    assert_eq!(link.uplink_bits_per_second(), Some(0));

    // A disconnect clears the reported zeros back to unknown.
    link.apply(network_connection(false));
    assert_eq!(link.downlink_bits_per_second(), None);
    assert_eq!(link.uplink_bits_per_second(), None);
}

#[test]
fn the_notifications_fold_in_the_order_they_arrive() {
    let mut link = EthernetLink::disconnected();
    link.apply(network_connection(true));
    link.apply(connection_speed_change(10_000_000, 20_000_000));
    link.apply(network_connection(false));
    link.apply(connection_speed_change(1_000, 2_000));
    assert!(!link.is_connected());
    assert_eq!(link.downlink_bits_per_second(), Some(1_000));
    assert_eq!(link.uplink_bits_per_second(), Some(2_000));
}
