//! Fuzz the boot report parser and the difference of two reports.
//!
//! The input is two reports back to back: `data[0..8]` is the report before and `data[8..16]` the
//! report after. The Kani harnesses prove the bound and the order for every pair; this holds the
//! same properties to the parser's own acceptance, so only pairs the parser admits are compared
//! (fuzz/README.md).

#![no_main]

use libfuzzer_sys::fuzz_target;
use universal_serial_bus_host::boot_keyboard::{BootReport, REPORT_BYTES, changes};

fuzz_target!(|data: &[u8]| {
    if data.len() < REPORT_BYTES * 2 {
        return;
    }
    let (Some(before), Some(after)) = (
        BootReport::parse(&data[..REPORT_BYTES]),
        BootReport::parse(&data[REPORT_BYTES..]),
    ) else {
        return;
    };

    // Eight modifiers, six releases and six presses at the most.
    let mut events = 0usize;
    for _ in changes(&before, &after) {
        events += 1;
    }
    assert!(events <= 20);

    // A report against itself changes nothing.
    assert_eq!(changes(&after, &after).count(), 0);
});
