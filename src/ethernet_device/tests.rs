//! The tests of the Ethernet module, over descriptors transcribed from two devices' `lsusb -v`
//! listings and the notifications and requests of ECM 1.2.

use super::*;
use EthernetDeviceError::*;

/// A Huawei E3372 long-term evolution (LTE) modem in its ECM mode, transcribed field by field from
/// an `lsusb -v` listing and not read from a device: one communications interface of subclass 6,
/// its three functional descriptors and its notification endpoint, the data interface with its bulk
/// pair, and the modem's mass storage interface, which the match passes over. The transcription is
/// in `tests/fixtures/transcribed/12d1-14dc/`.
const HUAWEI_E3372_ECM: &[u8; 94] =
    include_bytes!("../../tests/fixtures/transcribed/12d1-14dc/configuration.bin");

/// A Google Pixel 6a sharing its connection over NCM, transcribed from an `lsusb -v` listing and
/// not read from a device: an interface association, the communications interface of subclass 13
/// with its header, union, Ethernet networking and NCM functional descriptors, and a data interface
/// whose alternate setting 0 has no endpoint and whose alternate setting 1 has the bulk pair. The
/// transcription is in `tests/fixtures/transcribed/18d1-4eeb/`.
const GOOGLE_PIXEL_6A_NCM: &[u8; 94] =
    include_bytes!("../../tests/fixtures/transcribed/18d1-4eeb/configuration.bin");

/// QEMU's `usb-net` in its Ethernet control model configuration, whose data interface offers the
/// bulk pair only at alternate setting 1.
const QEMU_ETHERNET: [u8; 80] = [
    0x09, 0x02, 0x50, 0x00, 0x02, 0x01, 0x07, 0xc0, 0x32, //
    0x09, 0x04, 0x00, 0x00, 0x01, 0x02, 0x06, 0x00, 0x05, //
    0x05, 0x24, 0x00, 0x10, 0x01, //
    0x05, 0x24, 0x06, 0x00, 0x01, //
    0x0d, 0x24, 0x0f, 0x03, 0x00, 0x00, 0x00, 0x00, 0xea, 0x05, 0x00, 0x00, 0x00, //
    0x07, 0x05, 0x81, 0x03, 0x10, 0x00, 0x20, //
    0x09, 0x04, 0x01, 0x00, 0x00, 0x0a, 0x00, 0x00, 0x00, //
    0x09, 0x04, 0x01, 0x01, 0x02, 0x0a, 0x00, 0x00, 0x04, //
    0x07, 0x05, 0x82, 0x02, 0x40, 0x00, 0x00, //
    0x07, 0x05, 0x02, 0x02, 0x40, 0x00, 0x00,
];

/// `configuration` with the descriptor at `offset`, of `length` bytes, removed.
fn without<const N: usize>(
    configuration: &[u8; N],
    offset: usize,
    length: usize,
) -> ([u8; N], usize) {
    let mut changed = [0u8; N];
    changed[..offset].copy_from_slice(&configuration[..offset]);
    changed[offset..N - length].copy_from_slice(&configuration[offset + length..]);
    let total = N - length;
    changed[2] = total as u8;
    (changed, total)
}

#[test]
fn the_huawei_e3372_fixture_is_an_ecm_function() {
    let ethernet = find_ethernet_device(HUAWEI_E3372_ECM).unwrap();
    assert_eq!(ethernet.configuration_value(), 1);
    assert_eq!(ethernet.model(), EthernetModel::EthernetControlModel);
    assert_eq!(ethernet.control_interface(), 0);
    assert_eq!(ethernet.mac_address_string_index(), 7);
    assert_eq!(ethernet.maximum_segment_size_bytes(), 1514);
    assert_eq!(
        ethernet.network_control_model_release_binary_coded_decimal(),
        None
    );
    assert_eq!(ethernet.network_capabilities(), None);
    assert_eq!(ethernet.notification_endpoint(), 0x83);
    assert_eq!(ethernet.notification_maximum_packet_size_bytes(), 16);
    assert_eq!(ethernet.notification_interval(), 5);
    assert_eq!(ethernet.data_interface(), 1);
    assert_eq!(ethernet.data_alternate_setting(), 0);
    assert_eq!(ethernet.bulk_in_endpoint(), 0x82);
    assert_eq!(ethernet.bulk_in_maximum_packet_size_bytes(), 512);
    assert_eq!(ethernet.bulk_out_endpoint(), 0x02);
    assert_eq!(ethernet.bulk_out_maximum_packet_size_bytes(), 512);
}

#[test]
fn the_google_pixel_fixture_is_an_ncm_function() {
    let ethernet = find_ethernet_device(GOOGLE_PIXEL_6A_NCM).unwrap();
    assert_eq!(ethernet.configuration_value(), 1);
    assert_eq!(ethernet.model(), EthernetModel::NetworkControlModel);
    assert_eq!(ethernet.control_interface(), 0);
    assert_eq!(ethernet.mac_address_string_index(), 5);
    assert_eq!(ethernet.maximum_segment_size_bytes(), 1514);
    assert_eq!(
        ethernet.network_control_model_release_binary_coded_decimal(),
        Some(0x0100)
    );
    assert_eq!(ethernet.network_capabilities(), Some(0x11));
    assert_eq!(ethernet.notification_endpoint(), 0x82);
    assert_eq!(ethernet.notification_maximum_packet_size_bytes(), 16);
    assert_eq!(ethernet.notification_interval(), 9);
    assert_eq!(ethernet.data_interface(), 1);
    assert_eq!(ethernet.data_alternate_setting(), 1);
    assert_eq!(ethernet.bulk_in_endpoint(), 0x81);
    assert_eq!(ethernet.bulk_in_maximum_packet_size_bytes(), 512);
    assert_eq!(ethernet.bulk_out_endpoint(), 0x01);
    assert_eq!(ethernet.bulk_out_maximum_packet_size_bytes(), 512);
}

#[test]
fn the_data_interface_alternate_setting_that_holds_the_pair_is_the_one_taken() {
    let ethernet = find_ethernet_device(&QEMU_ETHERNET).unwrap();
    assert_eq!(ethernet.model(), EthernetModel::EthernetControlModel);
    assert_eq!(ethernet.data_alternate_setting(), 1);
    assert_eq!(
        (ethernet.bulk_in_endpoint(), ethernet.bulk_out_endpoint()),
        (0x82, 0x02)
    );
    assert_eq!(
        (
            ethernet.bulk_in_maximum_packet_size_bytes(),
            ethernet.bulk_out_maximum_packet_size_bytes()
        ),
        (64, 64)
    );
}

#[test]
fn each_functional_descriptor_is_required() {
    // The header, the union and the Ethernet networking descriptor.
    for (offset, length) in [(18, 5), (23, 5), (28, 13)] {
        let (configuration, total) = without(HUAWEI_E3372_ECM, offset, length);
        assert_eq!(
            find_ethernet_device(&configuration[..total]),
            Err(NoFunctionalDescriptor { interface: 0 }),
            "without the descriptor at {offset}"
        );
    }
    // NCM needs its own functional descriptor, and ECM refuses a device without one.
    let (configuration, total) = without(GOOGLE_PIXEL_6A_NCM, 49, 6);
    assert_eq!(
        find_ethernet_device(&configuration[..total]),
        Err(NoFunctionalDescriptor { interface: 0 })
    );
}

#[test]
fn an_ethernet_descriptor_before_the_header_is_not_read() {
    // The Ethernet descriptor opens the functional descriptors, and the header follows it. CDC 1.2
    // section 5.2.3 puts the header first, so the descriptor is not read and the interface is
    // incomplete.
    let configuration: [u8; 71] = [
        9, 2, 71, 0, 2, 1, 0, 0x80, 50, //
        9, 4, 0, 0, 1, 2, 6, 0, 0, //
        13, 0x24, 0x0f, 0, 0, 0, 0, 0, 0xea, 0x05, 0, 0, 0, //
        5, 0x24, 0, 0x10, 1, //
        5, 0x24, 6, 0, 1, //
        7, 5, 0x83, 3, 16, 0, 5, //
        9, 4, 1, 0, 2, 10, 0, 0, 0, //
        7, 5, 0x82, 2, 0, 2, 0, 7, 5, 0x02, 2, 0, 2, 0,
    ];
    assert_eq!(
        find_ethernet_device(&configuration),
        Err(NoFunctionalDescriptor { interface: 0 })
    );
}

#[test]
fn a_header_descriptor_shorter_than_five_bytes_is_not_read() {
    // The header is five bytes (CDC 1.2 section 5.2.3). A shorter one cannot carry its version, so
    // the match leaves it unread, and the union and Ethernet descriptors behind it are not read
    // either: the interface is incomplete.
    let configuration: [u8; 69] = [
        9, 2, 69, 0, 2, 1, 0, 0x80, 50, //
        9, 4, 0, 0, 1, 2, 6, 0, 0, //
        3, 0x24, 0, // a header descriptor of three bytes
        5, 0x24, 6, 0, 1, //
        13, 0x24, 0x0f, 0, 0, 0, 0, 0, 0xea, 0x05, 0, 0, 0, //
        7, 5, 0x83, 3, 16, 0, 5, //
        9, 4, 1, 0, 2, 10, 0, 0, 0, //
        7, 5, 0x82, 2, 0, 2, 0, 7, 5, 0x02, 2, 0, 2, 0,
    ];
    assert_eq!(
        find_ethernet_device(&configuration),
        Err(NoFunctionalDescriptor { interface: 0 })
    );
}

#[test]
fn an_ncm_descriptor_before_the_header_is_not_read() {
    // The header opens the functional descriptors, so the NCM descriptor before it stays unread
    // even on a function that ECM serves: the answer names no NCM version and no capabilities.
    let configuration: [u8; 77] = [
        9, 2, 77, 0, 2, 1, 0, 0x80, 50, //
        9, 4, 0, 0, 1, 2, 6, 0, 0, //
        6, 0x24, 0x1a, 0, 1, 0, // the NCM descriptor, before the header
        5, 0x24, 0, 0x10, 1, //
        5, 0x24, 6, 0, 1, //
        13, 0x24, 0x0f, 0, 0, 0, 0, 0, 0xea, 0x05, 0, 0, 0, //
        7, 5, 0x83, 3, 16, 0, 5, //
        9, 4, 1, 0, 2, 10, 0, 0, 0, //
        7, 5, 0x82, 2, 0, 2, 0, 7, 5, 0x02, 2, 0, 2, 0,
    ];
    let ethernet = find_ethernet_device(&configuration).unwrap();
    assert_eq!(
        ethernet.network_control_model_release_binary_coded_decimal(),
        None
    );
    assert_eq!(ethernet.network_capabilities(), None);
}

#[test]
fn the_union_must_name_its_own_interface() {
    let mut configuration = *HUAWEI_E3372_ECM;
    configuration[26] = 2;
    assert_eq!(
        find_ethernet_device(&configuration),
        Err(NoFunctionalDescriptor { interface: 0 })
    );
}

#[test]
fn the_notification_endpoint_is_required() {
    let (configuration, total) = without(HUAWEI_E3372_ECM, 41, 7);
    assert_eq!(
        find_ethernet_device(&configuration[..total]),
        Err(NoNotificationEndpoint { interface: 0 })
    );
    // An interrupt `OUT` endpoint is not one.
    let mut configuration = *HUAWEI_E3372_ECM;
    configuration[43] = 0x03;
    assert_eq!(
        find_ethernet_device(&configuration),
        Err(NoNotificationEndpoint { interface: 0 })
    );
}

#[test]
fn the_data_interface_must_follow_with_the_number_the_union_names() {
    let mut configuration = *HUAWEI_E3372_ECM;
    configuration[27] = 3;
    assert_eq!(
        find_ethernet_device(&configuration),
        Err(NoDataInterface { interface: 3 })
    );
}

#[test]
fn the_data_interface_needs_both_bulk_endpoints_in_one_alternate_setting() {
    // The data interface's only `IN` endpoint removed.
    let (configuration, total) = without(HUAWEI_E3372_ECM, 57, 7);
    assert_eq!(
        find_ethernet_device(&configuration[..total]),
        Err(NoBulkEndpoint { interface: 1 })
    );
    // An `IN` endpoint at alternate setting 0 and an `OUT` endpoint at alternate setting 1.
    let split: [u8; 80] = [
        9, 2, 80, 0, 2, 1, 0, 0x80, 50, //
        9, 4, 0, 0, 1, 2, 6, 0, 0, //
        5, 0x24, 0, 0x10, 1, //
        5, 0x24, 6, 0, 1, //
        13, 0x24, 0x0f, 0, 0, 0, 0, 0, 0xea, 0x05, 0, 0, 0, //
        7, 5, 0x83, 3, 16, 0, 5, //
        9, 4, 1, 0, 1, 10, 0, 0, 0, //
        7, 5, 0x81, 2, 0, 2, 0, //
        9, 4, 1, 1, 1, 10, 0, 0, 0, //
        7, 5, 0x02, 2, 0, 2, 0,
    ];
    assert_eq!(
        find_ethernet_device(&split),
        Err(NoBulkEndpoint { interface: 1 })
    );
}

#[test]
fn a_data_interface_of_another_number_is_not_the_one_taken() {
    // The union names interface 1, whose only endpoint is a bulk `IN`. Interface 2, which the
    // union does not name, holds the pair: the match passes it over rather than pairing it with
    // interface 1's number.
    let configuration: [u8; 87] = [
        9, 2, 87, 0, 3, 1, 0, 0x80, 50, //
        9, 4, 0, 0, 1, 2, 6, 0, 0, //
        5, 0x24, 0, 0x10, 1, //
        5, 0x24, 6, 0, 1, //
        13, 0x24, 0x0f, 0, 0, 0, 0, 0, 0xea, 0x05, 0, 0, 0, //
        7, 5, 0x83, 3, 16, 0, 5, //
        9, 4, 1, 0, 1, 10, 0, 0, 0, //
        7, 5, 0x81, 2, 0, 2, 0, //
        9, 4, 2, 0, 2, 10, 0, 0, 0, //
        7, 5, 0x82, 2, 0, 2, 0, 7, 5, 0x02, 2, 0, 2, 0,
    ];
    assert_eq!(
        find_ethernet_device(&configuration),
        Err(NoBulkEndpoint { interface: 1 })
    );
}

#[test]
fn a_serial_port_and_a_short_configuration_are_refused() {
    let serial = [
        9, 2, 32, 0, 1, 1, 0, 0x80, 50, //
        9, 4, 0, 0, 1, 2, 2, 1, 0, //
        5, 0x24, 0, 0x20, 1, //
        4, 0x24, 2, 2, //
        5, 0x24, 6, 0, 0, //
        7, 5, 0x81, 3, 10, 0, 10,
    ];
    assert_eq!(find_ethernet_device(&serial), Err(NoEthernetFunction));
    assert!(matches!(
        find_ethernet_device(&HUAWEI_E3372_ECM[..40]),
        Err(Descriptor(_))
    ));
}

#[test]
fn the_packet_filter_is_laid_out_as_section_six_two_three_says() {
    assert_eq!(
        set_ethernet_packet_filter(0, PACKET_TYPE_PROMISCUOUS).to_le_bytes(),
        [0x21, 0x43, 1, 0, 0, 0, 0, 0]
    );
    assert_eq!(
        set_ethernet_packet_filter(
            3,
            PACKET_TYPE_DIRECTED | PACKET_TYPE_BROADCAST | PACKET_TYPE_MULTICAST
        )
        .to_le_bytes(),
        [0x21, 0x43, 0x1c, 0, 3, 0, 0, 0]
    );
    assert_eq!(
        PACKET_TYPE_PROMISCUOUS
            | PACKET_TYPE_ALL_MULTICAST
            | PACKET_TYPE_DIRECTED
            | PACKET_TYPE_BROADCAST
            | PACKET_TYPE_MULTICAST,
        0x1f
    );
}

#[test]
fn the_network_connection_reads_both_values() {
    let connected = NetworkConnection::parse(&[0xa1, 0x00, 1, 0, 3, 0, 0, 0]).unwrap();
    assert!(connected.is_connected());
    assert_eq!(connected.interface(), 3);
    let disconnected = NetworkConnection::parse(&[0xa1, 0x00, 0, 0, 0, 0, 0, 0]).unwrap();
    assert!(!disconnected.is_connected());
}

#[test]
fn the_network_connection_refuses_other_notifications_and_values() {
    let good = [0xa1, 0x00, 1, 0, 0, 0, 0, 0];
    assert_eq!(
        NetworkConnection::parse(&good[..7]),
        Err(NotificationError::WrongLength {
            received_length_bytes: 7,
            needed_bytes: 8
        })
    );
    // Each header byte changed: request type, notification, value and length.
    for (index, value) in [(0, 0x21), (1, 0x2a), (2, 2), (3, 1), (6, 1), (7, 1)] {
        let mut notification = good;
        notification[index] = value;
        assert_eq!(
            NetworkConnection::parse(&notification),
            Err(NotificationError::NotThisNotification),
            "byte {index}"
        );
    }
}

#[test]
fn the_speed_change_reads_both_rates() {
    let change = ConnectionSpeedChange::parse(&[
        0xa1, 0x2a, 0, 0, 5, 0, 8, 0, //
        0x00, 0xe1, 0xf5, 0x05, 0x80, 0x84, 0x1e, 0x00,
    ])
    .unwrap();
    assert_eq!(change.interface(), 5);
    assert_eq!(change.downlink_bits_per_second(), 100_000_000);
    assert_eq!(change.uplink_bits_per_second(), 2_000_000);
}

#[test]
fn the_speed_change_refuses_other_notifications_and_lengths() {
    let good = [0xa1, 0x2a, 0, 0, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    assert_eq!(
        ConnectionSpeedChange::parse(&good[..15]),
        Err(NotificationError::WrongLength {
            received_length_bytes: 15,
            needed_bytes: 16
        })
    );
    for (index, value) in [(0, 0xa0), (1, 0x00), (2, 1), (3, 1), (6, 4), (7, 1)] {
        let mut notification = good;
        notification[index] = value;
        assert_eq!(
            ConnectionSpeedChange::parse(&notification),
            Err(NotificationError::NotThisNotification),
            "byte {index}"
        );
    }
}

#[test]
fn the_notification_parser_dispatches_by_code() {
    assert!(matches!(
        Notification::parse(&[0xa1, 0x00, 1, 0, 2, 0, 0, 0]),
        Ok(Notification::NetworkConnection(connection))
            if connection.interface() == 2 && connection.is_connected()
    ));
    assert!(matches!(
        Notification::parse(&[0xa1, 0x2a, 0, 0, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
        Ok(Notification::ConnectionSpeedChange(change)) if change.interface() == 0
    ));
    assert_eq!(
        Notification::parse(&[0xa1, 0x20, 0, 0, 0, 0, 0, 0]),
        Err(NotificationError::NotThisNotification)
    );
    assert_eq!(
        Notification::parse(&[]),
        Err(NotificationError::NotThisNotification)
    );
}

/// `NETWORK_CONNECTION` (connected, interface 2) and `CONNECTION_SPEED_CHANGE` (10 Mb/s down,
/// 1 Mb/s up) in one 24-byte transfer, the case FreeBSD's `cdce_intr_read_callback` walks.
const TWO_NOTIFICATIONS: [u8; 24] = [
    0xa1, 0x00, 1, 0, 2, 0, 0, 0, //
    0xa1, 0x2a, 0, 0, 2, 0, 8, 0, //
    0x80, 0x96, 0x98, 0, 0x40, 0x42, 0x0f, 0,
];

#[test]
fn the_walk_reads_each_notification_of_a_transfer() {
    let mut walk = notifications(&TWO_NOTIFICATIONS);
    assert!(matches!(
        walk.next(),
        Some(Ok(Notification::NetworkConnection(connection)))
            if connection.interface() == 2 && connection.is_connected()
    ));
    assert!(matches!(
        walk.next(),
        Some(Ok(Notification::ConnectionSpeedChange(change)))
            if change.downlink_bits_per_second() == 10_000_000
                && change.uplink_bits_per_second() == 1_000_000
    ));
    assert_eq!(walk.next(), None);
    assert_eq!(walk.next(), None);
    assert_eq!(notifications(&[]).next(), None);
    // The single parser refuses the same transfer whole.
    assert_eq!(
        Notification::parse(&TWO_NOTIFICATIONS),
        Err(NotificationError::WrongLength {
            received_length_bytes: 24,
            needed_bytes: 8
        })
    );
}

#[test]
fn the_walk_passes_over_another_notification_and_stops_at_a_cut_one() {
    // RESPONSE_AVAILABLE, then NETWORK_CONNECTION.
    let mut walk = notifications(&[
        0xa1, 0x01, 0, 0, 0, 0, 0, 0, //
        0xa1, 0x00, 0, 0, 0, 0, 0, 0,
    ]);
    assert_eq!(
        walk.next(),
        Some(Err(NotificationError::NotThisNotification))
    );
    assert!(matches!(
        walk.next(),
        Some(Ok(Notification::NetworkConnection(connection))) if !connection.is_connected()
    ));
    assert_eq!(walk.next(), None);
    // The speed change cut after twenty bytes: one whole notification, then the twelve left.
    let mut walk = notifications(&TWO_NOTIFICATIONS[..20]);
    assert!(matches!(walk.next(), Some(Ok(_))));
    assert_eq!(
        walk.next(),
        Some(Err(NotificationError::WrongLength {
            received_length_bytes: 12,
            needed_bytes: 16
        }))
    );
    assert_eq!(walk.next(), None);
    // A transfer cut inside a header.
    let mut walk = notifications(&TWO_NOTIFICATIONS[..5]);
    assert_eq!(
        walk.next(),
        Some(Err(NotificationError::WrongLength {
            received_length_bytes: 5,
            needed_bytes: 8
        }))
    );
    assert_eq!(walk.next(), None);
}

/// A device that takes 16-bit blocks only, receives up to 16 KiB and 32 frames per block, and asks
/// the frames it receives to start 2 bytes past a multiple of 4.
const PARAMETERS: [u8; 28] = [
    28, 0, 1, 0, 0, 0x40, 0, 0, 4, 0, 0, 0, 4, 0, 0, 0, //
    0, 0x40, 0, 0, 4, 0, 2, 0, 4, 0, 32, 0,
];

#[test]
fn the_parameters_request_asks_for_twenty_eight_bytes() {
    assert_eq!(
        get_transfer_block_parameters(3).to_le_bytes(),
        [0xa1, 0x80, 0, 0, 3, 0, 28, 0]
    );
}

#[test]
fn the_parameters_reply_answers_its_limits_and_layouts() {
    let parameters = TransferBlockParameters::parse(&PARAMETERS).unwrap();
    assert!(parameters.supports_transfer_block_16_bit());
    assert!(!parameters.supports_transfer_block_32_bit());
    assert_eq!(parameters.in_maximum_block_size_bytes(), 16_384);
    assert_eq!(parameters.out_maximum_block_size_bytes(), 16_384);
    assert_eq!(parameters.out_maximum_datagrams(), 32);
    let in_layout = parameters.in_layout().unwrap();
    assert_eq!(
        (
            in_layout.divisor_bytes(),
            in_layout.remainder_bytes(),
            in_layout.pointer_alignment_bytes()
        ),
        (4, 0, 4)
    );
    let out_layout = parameters.out_layout().unwrap();
    assert_eq!(
        (
            out_layout.divisor_bytes(),
            out_layout.remainder_bytes(),
            out_layout.pointer_alignment_bytes()
        ),
        (4, 2, 4)
    );
}

#[test]
fn the_parameters_reply_reads_each_format_bit_and_every_byte_of_a_size() {
    let mut both = PARAMETERS;
    both[2] = 3;
    // 0x0102_0304 bytes in and 0x0506_0708 out, every byte of each size distinct.
    both[4..8].copy_from_slice(&[4, 3, 2, 1]);
    both[16..20].copy_from_slice(&[8, 7, 6, 5]);
    let parameters = TransferBlockParameters::parse(&both).unwrap();
    assert!(
        parameters.supports_transfer_block_16_bit() && parameters.supports_transfer_block_32_bit()
    );
    assert_eq!(parameters.in_maximum_block_size_bytes(), 0x0102_0304);
    assert_eq!(parameters.out_maximum_block_size_bytes(), 0x0506_0708);
    let mut only_32 = PARAMETERS;
    only_32[2] = 2;
    let parameters = TransferBlockParameters::parse(&only_32).unwrap();
    assert!(
        !parameters.supports_transfer_block_16_bit() && parameters.supports_transfer_block_32_bit()
    );
    let mut neither = PARAMETERS;
    neither[2] = 0;
    let parameters = TransferBlockParameters::parse(&neither).unwrap();
    assert!(
        !parameters.supports_transfer_block_16_bit()
            && !parameters.supports_transfer_block_32_bit()
    );
}

#[test]
fn the_parameters_reply_refuses_other_lengths_and_unusable_layouts() {
    assert_eq!(
        TransferBlockParameters::parse(&PARAMETERS[..27]),
        Err(TransferBlockParametersError::WrongLength {
            received_length_bytes: 27
        })
    );
    let mut longer = PARAMETERS;
    longer[0] = 32;
    assert_eq!(
        TransferBlockParameters::parse(&longer),
        Err(TransferBlockParametersError::WrongStatedLength {
            stated_length_bytes: 32
        })
    );
    // A divisor of 0 and an alignment of 3 are no layout.
    let mut unusable = PARAMETERS;
    unusable[20] = 0;
    unusable[24] = 3;
    let parameters = TransferBlockParameters::parse(&unusable).unwrap();
    assert!(parameters.in_layout().is_ok());
    assert_eq!(
        parameters.out_layout(),
        transfer_block_16_bit::BlockLayout::new(0, 2, 3)
    );
    assert!(parameters.out_layout().is_err());
}

#[test]
fn the_refusals_print_one_line_each() {
    extern crate std;
    use std::string::ToString;
    assert_eq!(
        NoEthernetFunction.to_string(),
        "no Ethernet control model or network control model interface"
    );
    assert_eq!(
        NoFunctionalDescriptor { interface: 0 }.to_string(),
        "communications interface 0 lacks a header, union, Ethernet networking or NCM functional descriptor"
    );
    assert_eq!(
        NoNotificationEndpoint { interface: 0 }.to_string(),
        "communications interface 0 lacks an interrupt in endpoint"
    );
    assert_eq!(
        NoDataInterface { interface: 1 }.to_string(),
        "data interface 1 does not follow its union"
    );
    assert_eq!(
        NoBulkEndpoint { interface: 1 }.to_string(),
        "data interface 1 has no alternate setting with a bulk in and a bulk out endpoint"
    );
    assert_eq!(
        NotificationError::WrongLength {
            received_length_bytes: 7,
            needed_bytes: 8
        }
        .to_string(),
        "a notification of 7 bytes, not 8"
    );
    assert_eq!(
        NotificationError::NotThisNotification.to_string(),
        "not this Ethernet notification"
    );
    assert_eq!(
        TransferBlockParametersError::WrongLength {
            received_length_bytes: 27
        }
        .to_string(),
        "transfer block parameters of 27 bytes, not 28"
    );
    assert_eq!(
        TransferBlockParametersError::WrongStatedLength {
            stated_length_bytes: 32
        }
        .to_string(),
        "transfer block parameters that state 32 bytes, not 28"
    );
}

#[test]
fn the_accessors_answer_their_fields() {
    let value = EthernetDevice {
        configuration: 10,
        model: EthernetModel::NetworkControlModel,
        control_interface: 17,
        mac_address_string_index: 24,
        maximum_segment_size_bytes: 335,
        network_control_model_release_binary_coded_decimal: Some(0x0110),
        network_capabilities: Some(0x33),
        notification_endpoint: 38,
        notification_maximum_packet_size_bytes: 335,
        notification_interval: 52,
        data_interface: 59,
        data_alternate_setting: 66,
        bulk_in_endpoint: 73,
        bulk_in_maximum_packet_size_bytes: 363,
        bulk_out_endpoint: 80,
        bulk_out_maximum_packet_size_bytes: 377,
    };
    assert_eq!(value.configuration_value(), 10);
    assert_eq!(value.model(), EthernetModel::NetworkControlModel);
    assert_eq!(value.control_interface(), 17);
    assert_eq!(value.mac_address_string_index(), 24);
    assert_eq!(value.maximum_segment_size_bytes(), 335);
    assert_eq!(
        value.network_control_model_release_binary_coded_decimal(),
        Some(0x0110)
    );
    assert_eq!(value.network_capabilities(), Some(0x33));
    assert_eq!(value.notification_endpoint(), 38);
    assert_eq!(value.notification_maximum_packet_size_bytes(), 335);
    assert_eq!(value.notification_interval(), 52);
    assert_eq!(value.data_interface(), 59);
    assert_eq!(value.data_alternate_setting(), 66);
    assert_eq!(value.bulk_in_endpoint(), 73);
    assert_eq!(value.bulk_in_maximum_packet_size_bytes(), 363);
    assert_eq!(value.bulk_out_endpoint(), 80);
    assert_eq!(value.bulk_out_maximum_packet_size_bytes(), 377);
}

#[test]
fn the_ethernet_networking_descriptor_reads_every_field() {
    let descriptor = EthernetNetworkingDescriptor::parse(&[
        13, 0x24, 0x0f, 9, 0x0f, 0x00, 0x00, 0x40, 0xea, 0x05, 0x03, 0x80, 2,
    ])
    .unwrap();
    assert_eq!(descriptor.length_bytes(), 13);
    assert_eq!(descriptor.mac_address_string_index(), 9);
    assert_eq!(descriptor.ethernet_statistics(), 0x4000_000f);
    assert_eq!(descriptor.maximum_segment_size_bytes(), 1514);
    assert_eq!(descriptor.number_of_multicast_filters(), 3);
    assert!(descriptor.uses_multicast_filter_hashing());
    assert_eq!(descriptor.number_of_power_filters(), 2);
}

#[test]
fn the_network_control_model_descriptor_reads_every_field() {
    let descriptor =
        NetworkControlModelDescriptor::parse(&[6, 0x24, 0x1a, 0x00, 0x01, 0xbf]).unwrap();
    assert_eq!(descriptor.length_bytes(), 6);
    assert_eq!(descriptor.release_binary_coded_decimal(), 0x0100);
    assert_eq!(descriptor.capabilities(), 0xbf);
}

#[test]
fn a_buffer_shorter_than_the_layout_is_refused_as_truncated() {
    // Each buffer is shorter than its layout and declares a length no longer than itself, so
    // the declared-length check can not refuse it: only the layout size check can.
    assert_eq!(
        EthernetNetworkingDescriptor::parse(&[5, 0x24, 0x0f, 9, 0]),
        Err(DescriptorError::Truncated)
    );
    assert_eq!(
        NetworkControlModelDescriptor::parse(&[4, 0x24, 0x1a, 0]),
        Err(DescriptorError::Truncated)
    );
}

#[test]
fn a_functional_descriptor_shorter_than_it_declares_is_refused() {
    assert_eq!(
        EthernetNetworkingDescriptor::parse(&[13, 0x24, 0x0f, 9, 0, 0, 0, 0, 0xea, 0x05, 0, 0,]),
        Err(DescriptorError::Truncated)
    );
    assert_eq!(
        EthernetNetworkingDescriptor::parse(&[14, 0x24, 0x0f, 9, 0, 0, 0, 0, 0xea, 0x05, 0, 0, 0,]),
        Err(DescriptorError::Truncated)
    );
    assert_eq!(
        NetworkControlModelDescriptor::parse(&[6, 0x24, 0x1a, 0x00, 0x01]),
        Err(DescriptorError::Truncated)
    );
    assert_eq!(
        NetworkControlModelDescriptor::parse(&[7, 0x24, 0x1a, 0x00, 0x01, 0x03]),
        Err(DescriptorError::Truncated)
    );
}

#[test]
fn a_functional_descriptor_shorter_than_its_layout_is_refused() {
    assert_eq!(
        EthernetNetworkingDescriptor::parse(&[12, 0x24, 0x0f, 9, 0, 0, 0, 0, 0xea, 0x05, 0, 0, 0,]),
        Err(DescriptorError::NotThatDescriptor)
    );
    assert_eq!(
        EthernetNetworkingDescriptor::parse(&[13, 0x24, 0x1a, 9, 0, 0, 0, 0, 0xea, 0x05, 0, 0, 0,]),
        Err(DescriptorError::NotThatDescriptor)
    );
    assert_eq!(
        NetworkControlModelDescriptor::parse(&[5, 0x24, 0x1a, 0x00, 0x01, 0x03]),
        Err(DescriptorError::NotThatDescriptor)
    );
    assert_eq!(
        NetworkControlModelDescriptor::parse(&[6, 0x24, 0x0f, 0x00, 0x01, 0x03]),
        Err(DescriptorError::NotThatDescriptor)
    );
}

#[test]
fn a_value_at_the_document_maximum_is_read() {
    let ethernet = EthernetNetworkingDescriptor::parse(&[
        13, 0x24, 0x0f, 255, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 255,
    ])
    .unwrap();
    assert_eq!(ethernet.mac_address_string_index(), 255);
    assert_eq!(ethernet.ethernet_statistics(), u32::MAX);
    assert_eq!(ethernet.maximum_segment_size_bytes(), u16::MAX);
    assert_eq!(ethernet.number_of_multicast_filters(), 0x7fff);
    assert!(ethernet.uses_multicast_filter_hashing());
    assert_eq!(ethernet.number_of_power_filters(), u8::MAX);

    let network_control_model =
        NetworkControlModelDescriptor::parse(&[6, 0x24, 0x1a, 0xff, 0xff, 0xff]).unwrap();
    assert_eq!(
        network_control_model.release_binary_coded_decimal(),
        u16::MAX
    );
    assert_eq!(network_control_model.capabilities(), u8::MAX);
}

#[test]
fn the_ethernet_statistic_request_and_selectors_are_laid_out_as_table_nine_says() {
    assert_eq!(
        get_ethernet_statistic(3, ETHERNET_STATISTIC_TRANSMIT_OK).to_le_bytes(),
        [0xa1, 0x44, 1, 0, 3, 0, 4, 0]
    );
    assert_eq!(ETHERNET_STATISTIC_TRANSMIT_OK, 0x01);
    assert_eq!(ETHERNET_STATISTIC_RECEIVE_OK, 0x02);
    assert_eq!(ETHERNET_STATISTIC_TRANSMIT_MAXIMUM_COLLISIONS, 0x18);
    assert_eq!(ETHERNET_STATISTIC_TRANSMIT_TIMES_CARRIER_SENSE_LOST, 0x1c);
    assert_eq!(ETHERNET_STATISTIC_TRANSMIT_LATE_COLLISIONS, 0x1d);
}

#[test]
fn the_request_codes_are_tables_six_and_seven_two() {
    assert_eq!(
        [
            SET_ETHERNET_MULTICAST_FILTERS,
            SET_ETHERNET_POWER_MANAGEMENT_PATTERN_FILTER,
            GET_ETHERNET_POWER_MANAGEMENT_PATTERN_FILTER,
            SET_ETHERNET_PACKET_FILTER,
            GET_ETHERNET_STATISTIC,
        ],
        [0x40, 0x41, 0x42, 0x43, 0x44]
    );
    assert_eq!(
        [
            GET_TRANSFER_BLOCK_PARAMETERS,
            GET_NETWORK_ADDRESS,
            SET_NETWORK_ADDRESS,
            GET_TRANSFER_BLOCK_FORMAT,
            SET_TRANSFER_BLOCK_FORMAT,
            GET_TRANSFER_BLOCK_INPUT_SIZE,
            SET_TRANSFER_BLOCK_INPUT_SIZE,
            GET_MAXIMUM_DATAGRAM_SIZE,
            SET_MAXIMUM_DATAGRAM_SIZE,
            GET_CRC_MODE,
            SET_CRC_MODE,
        ],
        [
            0x80, 0x81, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8a
        ]
    );
    assert_eq!(TRANSFER_BLOCK_FORMAT_16_BIT, 0);
    assert_eq!(TRANSFER_BLOCK_FORMAT_32_BIT, 1);
}

#[test]
fn the_network_control_model_requests_are_laid_out_with_their_fields() {
    assert_eq!(
        get_network_address(2).to_le_bytes(),
        [0xa1, 0x81, 0, 0, 2, 0, 6, 0]
    );
    assert_eq!(
        set_network_address(2).to_le_bytes(),
        [0x21, 0x82, 0, 0, 2, 0, 6, 0]
    );
    assert_eq!(
        get_transfer_block_format(1).to_le_bytes(),
        [0xa1, 0x83, 0, 0, 1, 0, 2, 0]
    );
    assert_eq!(
        set_transfer_block_format(1, TRANSFER_BLOCK_FORMAT_32_BIT).to_le_bytes(),
        [0x21, 0x84, 1, 0, 1, 0, 0, 0]
    );
    assert_eq!(
        get_transfer_block_input_size(1).to_le_bytes(),
        [0xa1, 0x85, 0, 0, 1, 0, 8, 0]
    );
    assert_eq!(
        set_transfer_block_input_size(1).to_le_bytes(),
        [0x21, 0x86, 0, 0, 1, 0, 4, 0]
    );
    assert_eq!(
        get_maximum_datagram_size(1).to_le_bytes(),
        [0xa1, 0x87, 0, 0, 1, 0, 2, 0]
    );
    assert_eq!(
        set_maximum_datagram_size(1).to_le_bytes(),
        [0x21, 0x88, 0, 0, 1, 0, 2, 0]
    );
    assert_eq!(
        get_crc_mode(1).to_le_bytes(),
        [0xa1, 0x89, 0, 0, 1, 0, 2, 0]
    );
    assert_eq!(
        set_crc_mode(1, true).to_le_bytes(),
        [0x21, 0x8a, 1, 0, 1, 0, 0, 0]
    );
    assert_eq!(
        set_crc_mode(1, false).to_le_bytes(),
        [0x21, 0x8a, 0, 0, 1, 0, 0, 0]
    );
}
