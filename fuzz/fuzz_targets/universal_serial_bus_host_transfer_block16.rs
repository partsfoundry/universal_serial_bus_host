//! Fuzz the 16-bit transfer block with whatever a device chose to send.
//!
//! The input is one byte string, handed to the transfer header parser and the block reader. The
//! reader is run once on the string as it is and once with `wBlockLength` set to the string's
//! length, so that every input reaches the datagram pointers and not only those whose block length
//! fits. Every datagram an accepted block answers must lie after the header, inside the block and
//! clear of every datagram pointer, and name its own bytes, and no input may panic. The crate's
//! Kani harnesses prove the reader total up to 32 bytes in one shape; this reaches the longer
//! blocks a real device sends (fuzz/README.md).

#![no_main]

use libfuzzer_sys::fuzz_target;
use universal_serial_bus_host::ethernet_device::transfer_block_16_bit::{
    TransferBlock16Bit, TransferHeader16Bit,
};

fuzz_target!(|data: &[u8]| {
    let _ = TransferHeader16Bit::parse(data);
    read(data);
    if data.len() >= 10 {
        let mut whole = data.to_vec();
        let block_length = u16::try_from(whole.len()).unwrap_or(u16::MAX);
        whole[8..10].copy_from_slice(&block_length.to_le_bytes());
        read(&whole);
    }
});

/// The properties the reader exists for: every datagram lies after the header, inside the block
/// and clear of every datagram pointer in the chain, and names its own bytes.
fn read(block: &[u8]) {
    let Ok(transfer) = TransferBlock16Bit::parse(block) else {
        return;
    };
    let block_length = if transfer.header().block_length_bytes() == 0 {
        block.len()
    } else {
        usize::from(transfer.header().block_length_bytes())
    };
    for datagram in transfer.datagrams() {
        let start = usize::from(datagram.offset_bytes());
        let end = start + usize::from(datagram.length_bytes());
        assert!(start >= 12);
        assert!(end <= block_length);
        let mut pointer = usize::from(transfer.header().datagram_pointer_offset_bytes());
        while pointer != 0 {
            let pointer_end =
                pointer + usize::from(u16::from_le_bytes([block[pointer + 4], block[pointer + 5]]));
            assert!(end <= pointer || start >= pointer_end);
            pointer = usize::from(u16::from_le_bytes([block[pointer + 6], block[pointer + 7]]));
        }
        assert_eq!(datagram.bytes(), &block[start..end]);
    }
}
