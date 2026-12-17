//! Fuzz the report descriptor parser with whatever a device chose to send.
//!
//! The input is one report descriptor, handed to the item reader, to the main item parser, to the
//! report layout and, as if it were a report, to the value reader. The crate's Kani harnesses
//! prove the readers total up to 8 bytes; a real descriptor runs from about 50 bytes to a few
//! kilobytes, with nested collections, pushed global state and long lists of usages, which is what
//! this target reaches (fuzz/README.md).

#![no_main]

use libfuzzer_sys::fuzz_target;
use universal_serial_bus_host::human_interface_device::{
    FieldKind, ItemType, MAXIMUM_COLLECTION_DEPTH, MainItem, items, main_items,
    report_field_locations,
};

fuzz_target!(|data: &[u8]| {
    // The items tile the descriptor: each starts where the last ended, and a read without a
    // refusal ends at the last byte.
    let mut position = 0;
    let mut refused = false;
    for read in items(data) {
        match read {
            Ok(item) => {
                assert_eq!(item.offset_bytes(), position);
                let header_length_bytes = if item.item_type() == ItemType::Long {
                    3
                } else {
                    1
                };
                position += header_length_bytes + item.data().len();
            }
            Err(_) => refused = true,
        }
    }
    assert!(refused || position == data.len());

    // The parse closes every collection it opens and keeps within its bounds.
    let mut open = 0_usize;
    let mut refused = false;
    let mut reports: Vec<(FieldKind, Option<u8>)> = Vec::new();
    for parsed in main_items(data) {
        assert!(!refused);
        match parsed {
            Ok(MainItem::Collection { .. }) => {
                open += 1;
                assert!(open <= MAXIMUM_COLLECTION_DEPTH);
            }
            Ok(MainItem::EndCollection) => open = open.checked_sub(1).unwrap(),
            Ok(MainItem::Field(field)) => {
                // The usages count what they yield, and a jump lands where single steps do. A
                // range may name 65,536 usages, so the walk stops at the first few thousand.
                let (low, high) = field.usages().size_hint();
                assert_eq!(Some(low), high);
                let mut stepped = field.usages();
                for (index, usage) in field.usages().take(4096).enumerate() {
                    assert_eq!(field.usages().nth(index), Some(usage));
                    assert_eq!(stepped.next(), Some(usage));
                    assert_eq!(stepped.size_hint().0, low - index - 1);
                }
                if low <= 4096 {
                    assert_eq!(field.usages().count(), low);
                    assert_eq!(field.usages().nth(low), None);
                }
                assert_ne!(field.report_id(), Some(0));
                let report = (field.kind(), field.report_id());
                if !reports.contains(&report) {
                    reports.push(report);
                }
            }
            Ok(_) => {}
            Err(_) => refused = true,
        }
    }
    assert!(refused || open == 0);

    // Each report's layout packs its fields from bit 0, and a field's values are read from the
    // descriptor's own bytes as if they were a report: either the report is refused, or it yields
    // exactly the field's count of values without reading past it.
    if !refused {
        for (kind, report_id) in reports {
            let mut next = 0_u64;
            let mut found = false;
            for location in report_field_locations(data, kind, report_id) {
                let location = location.expect("the descriptor parses");
                found = true;
                assert_eq!(location.field().kind(), kind);
                assert_eq!(location.field().report_id(), report_id);
                assert_eq!(location.offset_bits(), next);
                next = next.saturating_add(
                    u64::from(location.field().report_size_bits())
                        * u64::from(location.field().report_count()),
                );
                if let Ok(values) = location.values(data) {
                    assert_eq!(values.len(), location.field().report_count() as usize);
                    for _ in values.take(4096) {}
                }
            }
            assert!(found, "a report main_items named yields a field");
        }
    }
});
