//! The tests of the 16-bit transfer block: a block read, a block built, and every refusal.

use super::*;

extern crate std;

use std::vec::Vec;

/// A block of one three-byte frame, laid out by hand as NCM 1.0 section 3 lays it out.
const ONE_FRAME: [u8; 32] = [
    0x4e, 0x43, 0x4d, 0x48, 12, 0, 3, 0, 32, 0, 12, 0, // header: sequence 3, 32 bytes
    0x4e, 0x43, 0x4d, 0x30, 16, 0, 0, 0, // pointer: no CRC, 16 bytes, no next
    28, 0, 3, 0, // one frame at 28, three bytes
    0, 0, 0, 0, // and the zero entry that ends the list
    0xaa, 0xbb, 0xcc, 0, // the frame and its padding
];

#[test]
fn the_header_round_trips() {
    let header = TransferHeader16Bit::new(7, 44, 12);
    assert_eq!(header.sequence(), 7);
    assert_eq!(header.block_length_bytes(), 44);
    assert_eq!(header.datagram_pointer_offset_bytes(), 12);
    let bytes = header.to_le_bytes();
    assert_eq!(bytes, [0x4e, 0x43, 0x4d, 0x48, 12, 0, 7, 0, 44, 0, 12, 0]);
    assert_eq!(TransferHeader16Bit::parse(&bytes), Ok(header));
}

#[test]
fn the_header_refuses_short_and_foreign_bytes() {
    assert_eq!(
        TransferHeader16Bit::parse(&ONE_FRAME[..11]),
        Err(TransferBlock16BitError::WrongLength {
            received_length_bytes: 11,
            needed_bytes: 12
        })
    );
    let mut foreign = ONE_FRAME;
    foreign[0] = 0x48;
    assert_eq!(
        TransferHeader16Bit::parse(&foreign),
        Err(TransferBlock16BitError::NotATransferBlock16Bit)
    );
    let mut short_header = ONE_FRAME;
    short_header[4] = 13;
    assert_eq!(
        TransferHeader16Bit::parse(&short_header),
        Err(TransferBlock16BitError::NotATransferBlock16Bit)
    );
}

#[test]
fn a_block_reads_back_with_its_frame() {
    let transfer = TransferBlock16Bit::parse(&ONE_FRAME).unwrap();
    assert_eq!(transfer.header().sequence(), 3);
    assert_eq!(transfer.header().block_length_bytes(), 32);
    let datagrams: Vec<_> = transfer.datagrams().collect();
    assert_eq!(datagrams.len(), 1);
    assert_eq!(datagrams[0].offset_bytes(), 28);
    assert_eq!(datagrams[0].length_bytes(), 3);
    assert_eq!(datagrams[0].bytes(), [0xaa, 0xbb, 0xcc]);
}

#[test]
fn a_zero_block_length_reads_the_transfer() {
    let mut block = ONE_FRAME;
    block[8] = 0;
    block[9] = 0;
    let transfer = TransferBlock16Bit::parse(&block).unwrap();
    assert_eq!(transfer.header().block_length_bytes(), 0);
    assert_eq!(transfer.datagrams().count(), 1);
}

#[test]
fn a_crc_pointer_is_read_the_same_way() {
    let mut block = ONE_FRAME;
    block[12..16]
        .copy_from_slice(&DATAGRAM_POINTER_16_BIT_CYCLIC_REDUNDANCY_CHECK_SIGNATURE.to_le_bytes());
    assert_eq!(
        TransferBlock16Bit::parse(&block)
            .unwrap()
            .datagrams()
            .next()
            .map(|d| d.length_bytes()),
        Some(3)
    );
}

#[test]
fn the_datagrams_come_in_order_across_two_pointers() {
    // A header of 12 bytes, two pointers of 16 each at 12 and 28, and two frames at 44 and 48.
    let mut block = [0u8; 52];
    block[..12].copy_from_slice(&TransferHeader16Bit::new(1, 52, 12).to_le_bytes());
    block[12..16].copy_from_slice(
        &DATAGRAM_POINTER_16_BIT_NO_CYCLIC_REDUNDANCY_CHECK_SIGNATURE.to_le_bytes(),
    );
    block[16..18].copy_from_slice(&16u16.to_le_bytes());
    block[18..20].copy_from_slice(&28u16.to_le_bytes());
    block[20..24].copy_from_slice(&[44, 0, 3, 0]);
    block[24..28].fill(0);
    block[28..32].copy_from_slice(
        &DATAGRAM_POINTER_16_BIT_NO_CYCLIC_REDUNDANCY_CHECK_SIGNATURE.to_le_bytes(),
    );
    block[32..34].copy_from_slice(&16u16.to_le_bytes());
    block[34..36].fill(0);
    block[36..40].copy_from_slice(&[48, 0, 2, 0]);
    block[40..44].fill(0);
    block[44..47].copy_from_slice(&[1, 2, 3]);
    block[48..50].copy_from_slice(&[4, 5]);
    let datagrams: Vec<_> = TransferBlock16Bit::parse(&block)
        .unwrap()
        .datagrams()
        .collect();
    assert_eq!(datagrams.len(), 2);
    assert_eq!(datagrams[0].bytes(), [1, 2, 3]);
    assert_eq!(datagrams[1].bytes(), [4, 5]);
}

#[test]
fn the_walk_reads_each_next_pointer_from_the_pointer_itself() {
    // The same two-pointer block with the first block of a transfer's sequence number, 0. The
    // sequence number sits in the transfer header six bytes before the first pointer's own
    // six-byte offset, so a walk that read the next pointer from there instead of from the
    // pointer it is leaving would read 0 and stop after the first pointer's frame.
    let mut block = [0u8; 52];
    block[..12].copy_from_slice(&TransferHeader16Bit::new(0, 52, 12).to_le_bytes());
    block[12..16].copy_from_slice(
        &DATAGRAM_POINTER_16_BIT_NO_CYCLIC_REDUNDANCY_CHECK_SIGNATURE.to_le_bytes(),
    );
    block[16..18].copy_from_slice(&16u16.to_le_bytes());
    block[18..20].copy_from_slice(&28u16.to_le_bytes());
    block[20..24].copy_from_slice(&[44, 0, 3, 0]);
    block[24..28].fill(0);
    block[28..32].copy_from_slice(
        &DATAGRAM_POINTER_16_BIT_NO_CYCLIC_REDUNDANCY_CHECK_SIGNATURE.to_le_bytes(),
    );
    block[32..34].copy_from_slice(&16u16.to_le_bytes());
    block[34..36].fill(0);
    block[36..40].copy_from_slice(&[48, 0, 2, 0]);
    block[40..44].fill(0);
    block[44..47].copy_from_slice(&[1, 2, 3]);
    block[48..50].copy_from_slice(&[4, 5]);
    let datagrams: Vec<_> = TransferBlock16Bit::parse(&block)
        .unwrap()
        .datagrams()
        .collect();
    assert_eq!(datagrams.len(), 2);
    assert_eq!(datagrams[0].bytes(), [1, 2, 3]);
    assert_eq!(datagrams[1].bytes(), [4, 5]);
}

/// The block Linux's `f_ncm` gadget sends (`package_for_tx`): the transfer header, the frames,
/// then the datagram pointer at the end. One 60-byte frame at 12 and the pointer at 72.
fn gadget_block() -> [u8; 88] {
    let mut block = [0u8; 88];
    block[..12].copy_from_slice(&TransferHeader16Bit::new(5, 88, 72).to_le_bytes());
    for (byte, value) in block[12..72].iter_mut().zip(1u8..) {
        *byte = value;
    }
    block[72..76].copy_from_slice(
        &DATAGRAM_POINTER_16_BIT_NO_CYCLIC_REDUNDANCY_CHECK_SIGNATURE.to_le_bytes(),
    );
    block[76..78].copy_from_slice(&16u16.to_le_bytes());
    block[80..84].copy_from_slice(&[12, 0, 60, 0]);
    block
}

#[test]
fn a_frame_before_its_pointer_reads_as_the_linux_gadget_lays_it_out() {
    let block = gadget_block();
    let datagrams: Vec<_> = TransferBlock16Bit::parse(&block)
        .unwrap()
        .datagrams()
        .collect();
    assert_eq!(datagrams.len(), 1);
    assert_eq!(datagrams[0].offset_bytes(), 12);
    assert_eq!(datagrams[0].bytes(), &block[12..72]);
}

#[test]
fn a_frame_off_a_four_byte_boundary_reads() {
    // A device whose payload remainder is 2 starts its frame at 14.
    let mut block = gadget_block();
    block[80..84].copy_from_slice(&[14, 0, 58, 0]);
    let datagrams: Vec<_> = TransferBlock16Bit::parse(&block)
        .unwrap()
        .datagrams()
        .collect();
    assert_eq!(datagrams[0].bytes(), &block[14..72]);
}

#[test]
fn a_frame_in_the_header_or_over_any_pointer_is_refused() {
    let mut block = gadget_block();
    block[80..84].copy_from_slice(&[8, 0, 60, 0]);
    assert_eq!(
        TransferBlock16Bit::parse(&block),
        Err(TransferBlock16BitError::DatagramInHeader { offset_bytes: 8 })
    );
    // One byte too long: the frame runs into its own pointer at 72.
    let mut block = gadget_block();
    block[80..84].copy_from_slice(&[12, 0, 61, 0]);
    assert_eq!(
        TransferBlock16Bit::parse(&block),
        Err(TransferBlock16BitError::DatagramOverlapsPointer {
            offset_bytes: 12,
            pointer_offset_bytes: 72
        })
    );
    // A frame listed by the first pointer that runs over the second pointer of the chain.
    let mut block = [0u8; 64];
    block[..12].copy_from_slice(&TransferHeader16Bit::new(1, 64, 12).to_le_bytes());
    block[12..16].copy_from_slice(
        &DATAGRAM_POINTER_16_BIT_NO_CYCLIC_REDUNDANCY_CHECK_SIGNATURE.to_le_bytes(),
    );
    block[16..18].copy_from_slice(&16u16.to_le_bytes());
    block[18..20].copy_from_slice(&32u16.to_le_bytes());
    block[20..24].copy_from_slice(&[28, 0, 8, 0]);
    block[32..36].copy_from_slice(
        &DATAGRAM_POINTER_16_BIT_NO_CYCLIC_REDUNDANCY_CHECK_SIGNATURE.to_le_bytes(),
    );
    block[36..38].copy_from_slice(&16u16.to_le_bytes());
    block[40..44].copy_from_slice(&[48, 0, 3, 0]);
    assert_eq!(
        TransferBlock16Bit::parse(&block),
        Err(TransferBlock16BitError::DatagramOverlapsPointer {
            offset_bytes: 28,
            pointer_offset_bytes: 32
        })
    );
    block[20..24].copy_from_slice(&[28, 0, 4, 0]);
    assert_eq!(
        TransferBlock16Bit::parse(&block)
            .unwrap()
            .datagrams()
            .count(),
        2
    );
}

#[test]
fn a_next_pointer_inside_the_one_naming_it_is_refused() {
    let mut block = [0u8; 64];
    block[..12].copy_from_slice(&TransferHeader16Bit::new(1, 64, 12).to_le_bytes());
    block[12..16].copy_from_slice(
        &DATAGRAM_POINTER_16_BIT_NO_CYCLIC_REDUNDANCY_CHECK_SIGNATURE.to_le_bytes(),
    );
    block[16..18].copy_from_slice(&16u16.to_le_bytes());
    block[18..20].copy_from_slice(&24u16.to_le_bytes());
    block[20..24].copy_from_slice(&[48, 0, 3, 0]);
    assert_eq!(
        TransferBlock16Bit::parse(&block),
        Err(TransferBlock16BitError::DatagramPointerChain {
            from_offset_bytes: 12,
            to_offset_bytes: 24
        })
    );
}

#[test]
fn a_frame_that_starts_inside_a_pointer_is_refused() {
    // The pointer covers 32 to 48 and lists a frame from 40 to 52, which starts inside it.
    let mut block = [0u8; 64];
    block[..12].copy_from_slice(&TransferHeader16Bit::new(1, 64, 32).to_le_bytes());
    block[32..36].copy_from_slice(
        &DATAGRAM_POINTER_16_BIT_NO_CYCLIC_REDUNDANCY_CHECK_SIGNATURE.to_le_bytes(),
    );
    block[36..38].copy_from_slice(&16u16.to_le_bytes());
    block[40..44].copy_from_slice(&[40, 0, 12, 0]);
    assert_eq!(
        TransferBlock16Bit::parse(&block),
        Err(TransferBlock16BitError::DatagramOverlapsPointer {
            offset_bytes: 40,
            pointer_offset_bytes: 32
        })
    );
}

#[test]
fn a_next_pointer_back_to_an_earlier_offset_is_refused() {
    // The first pointer, at 40, names a well-formed pointer at 12 that ends the chain. The reader
    // refuses the step back, so no chain can come round to a pointer it has already read.
    let mut block = [0u8; 64];
    block[..12].copy_from_slice(&TransferHeader16Bit::new(1, 64, 40).to_le_bytes());
    block[12..16].copy_from_slice(
        &DATAGRAM_POINTER_16_BIT_NO_CYCLIC_REDUNDANCY_CHECK_SIGNATURE.to_le_bytes(),
    );
    block[16..18].copy_from_slice(&16u16.to_le_bytes());
    block[20..24].copy_from_slice(&[28, 0, 4, 0]);
    block[40..44].copy_from_slice(
        &DATAGRAM_POINTER_16_BIT_NO_CYCLIC_REDUNDANCY_CHECK_SIGNATURE.to_le_bytes(),
    );
    block[44..46].copy_from_slice(&16u16.to_le_bytes());
    block[46..48].copy_from_slice(&12u16.to_le_bytes());
    block[48..52].copy_from_slice(&[56, 0, 4, 0]);
    assert_eq!(
        TransferBlock16Bit::parse(&block),
        Err(TransferBlock16BitError::DatagramPointerChain {
            from_offset_bytes: 40,
            to_offset_bytes: 12
        })
    );
}

#[test]
fn the_reader_refuses_a_chain_that_does_not_move_on() {
    // The first pointer names a next pointer past the block.
    let mut block = [0u8; 52];
    block[..12].copy_from_slice(&TransferHeader16Bit::new(1, 52, 12).to_le_bytes());
    block[12..16].copy_from_slice(
        &DATAGRAM_POINTER_16_BIT_NO_CYCLIC_REDUNDANCY_CHECK_SIGNATURE.to_le_bytes(),
    );
    block[16..18].copy_from_slice(&16u16.to_le_bytes());
    block[18..20].copy_from_slice(&60u16.to_le_bytes());
    block[20..24].copy_from_slice(&[32, 0, 3, 0]);
    block[24..28].fill(0);
    block[32..35].copy_from_slice(&[1, 2, 3]);
    assert_eq!(
        TransferBlock16Bit::parse(&block),
        Err(TransferBlock16BitError::DatagramPointerChain {
            from_offset_bytes: 12,
            to_offset_bytes: 60
        })
    );
    // The first pointer names a next pointer whose eight bytes end exactly at the block's length.
    let mut block = [0u8; 52];
    block[..12].copy_from_slice(&TransferHeader16Bit::new(1, 52, 12).to_le_bytes());
    block[12..16].copy_from_slice(
        &DATAGRAM_POINTER_16_BIT_NO_CYCLIC_REDUNDANCY_CHECK_SIGNATURE.to_le_bytes(),
    );
    block[16..18].copy_from_slice(&16u16.to_le_bytes());
    block[18..20].copy_from_slice(&44u16.to_le_bytes());
    block[20..24].copy_from_slice(&[32, 0, 3, 0]);
    block[24..28].fill(0);
    block[32..35].copy_from_slice(&[1, 2, 3]);
    block[44..48].copy_from_slice(
        &DATAGRAM_POINTER_16_BIT_NO_CYCLIC_REDUNDANCY_CHECK_SIGNATURE.to_le_bytes(),
    );
    block[48..50].copy_from_slice(&16u16.to_le_bytes());
    assert_eq!(
        TransferBlock16Bit::parse(&block),
        Err(TransferBlock16BitError::DatagramPointerLength {
            offset_bytes: 44,
            length_bytes: 16
        })
    );
}

#[test]
fn the_reader_refuses_each_broken_field() {
    let mut block = ONE_FRAME;
    block[8] = 40;
    assert_eq!(
        TransferBlock16Bit::parse(&block),
        Err(TransferBlock16BitError::LengthOutsideBlock {
            block_length_bytes: 40,
            received_length_bytes: 32
        })
    );
    let mut block = ONE_FRAME;
    block[10] = 11;
    assert_eq!(
        TransferBlock16Bit::parse(&block),
        Err(TransferBlock16BitError::DatagramPointerOutsideBlock {
            offset_bytes: 11,
            block_length_bytes: 32
        })
    );
    let mut block = ONE_FRAME;
    block[12] = 0x48;
    assert_eq!(
        TransferBlock16Bit::parse(&block),
        Err(TransferBlock16BitError::NotADatagramPointer {
            offset_bytes: 12,
            signature: 0x304d_4348
        })
    );
    let mut block = ONE_FRAME;
    block[16] = 12;
    assert_eq!(
        TransferBlock16Bit::parse(&block),
        Err(TransferBlock16BitError::DatagramPointerLength {
            offset_bytes: 12,
            length_bytes: 12
        })
    );
    let mut block = ONE_FRAME;
    block[16] = 32;
    assert_eq!(
        TransferBlock16Bit::parse(&block),
        Err(TransferBlock16BitError::DatagramPointerLength {
            offset_bytes: 12,
            length_bytes: 32
        })
    );
    let mut block = ONE_FRAME;
    block[20..24].copy_from_slice(&[28, 0, 3, 0]);
    block[24..28].copy_from_slice(&[28, 0, 3, 0]);
    assert_eq!(
        TransferBlock16Bit::parse(&block),
        Err(TransferBlock16BitError::DatagramPointerNotTerminated { offset_bytes: 12 })
    );
    let mut block = ONE_FRAME;
    block[20..24].copy_from_slice(&[20, 0, 3, 0]);
    assert_eq!(
        TransferBlock16Bit::parse(&block),
        Err(TransferBlock16BitError::DatagramOverlapsPointer {
            offset_bytes: 20,
            pointer_offset_bytes: 12
        })
    );
    let mut block = ONE_FRAME;
    block[20..24].copy_from_slice(&[28, 0, 0, 0]);
    assert_eq!(
        TransferBlock16Bit::parse(&block),
        Err(TransferBlock16BitError::EmptyDatagram { offset_bytes: 28 })
    );
    let mut block = ONE_FRAME;
    block[20..24].copy_from_slice(&[28, 0, 5, 0]);
    assert_eq!(
        TransferBlock16Bit::parse(&block),
        Err(TransferBlock16BitError::DatagramOutsideBlock {
            offset_bytes: 28,
            length_bytes: 5,
            block_length_bytes: 32
        })
    );
    let mut block = ONE_FRAME;
    block[18] = 12;
    assert_eq!(
        TransferBlock16Bit::parse(&block),
        Err(TransferBlock16BitError::DatagramPointerChain {
            from_offset_bytes: 12,
            to_offset_bytes: 12
        })
    );
}

#[test]
fn a_terminator_before_the_end_of_its_pointer_is_refused() {
    // A pointer of 20 bytes: a frame, the zero entry, and a third entry after it.
    let mut block = [0u8; 36];
    block[..12].copy_from_slice(&TransferHeader16Bit::new(1, 36, 12).to_le_bytes());
    block[12..16].copy_from_slice(
        &DATAGRAM_POINTER_16_BIT_NO_CYCLIC_REDUNDANCY_CHECK_SIGNATURE.to_le_bytes(),
    );
    block[16..18].copy_from_slice(&20u16.to_le_bytes());
    block[20..24].copy_from_slice(&[32, 0, 3, 0]);
    block[24..28].fill(0);
    block[28..32].copy_from_slice(&[32, 0, 3, 0]);
    block[32..35].copy_from_slice(&[1, 2, 3]);
    assert_eq!(
        TransferBlock16Bit::parse(&block),
        Err(TransferBlock16BitError::DatagramPointerNotTerminated { offset_bytes: 12 })
    );
}

#[test]
fn a_block_length_below_the_header_is_refused() {
    let mut block = ONE_FRAME;
    block[8] = 8;
    block[9] = 0;
    assert_eq!(
        TransferBlock16Bit::parse(&block),
        Err(TransferBlock16BitError::LengthOutsideBlock {
            block_length_bytes: 8,
            received_length_bytes: 32
        })
    );
    // A header alone is twelve bytes, and no datagram pointer fits after it.
    let mut header_only = [0u8; 12];
    header_only.copy_from_slice(&TransferHeader16Bit::new(1, 12, 12).to_le_bytes());
    assert_eq!(
        TransferBlock16Bit::parse(&header_only),
        Err(TransferBlock16BitError::DatagramPointerOutsideBlock {
            offset_bytes: 12,
            block_length_bytes: 12
        })
    );
}

#[test]
fn a_datagram_pointer_the_header_or_the_end_leaves_no_room_for_is_refused() {
    // A pointer at 8 sits inside the transfer header.
    let mut block = ONE_FRAME;
    block[10] = 8;
    assert_eq!(
        TransferBlock16Bit::parse(&block),
        Err(TransferBlock16BitError::DatagramPointerOutsideBlock {
            offset_bytes: 8,
            block_length_bytes: 32
        })
    );
    // A pointer at 28 has only four bytes before the block ends.
    let mut block = ONE_FRAME;
    block[10] = 28;
    assert_eq!(
        TransferBlock16Bit::parse(&block),
        Err(TransferBlock16BitError::DatagramPointerOutsideBlock {
            offset_bytes: 28,
            block_length_bytes: 32
        })
    );
    // A pointer at 28 with exactly its eight-byte header to a 36-byte block's end: the pointer
    // itself runs past the block, which is no fault of its offset.
    let mut block = [0u8; 36];
    block[..12].copy_from_slice(&TransferHeader16Bit::new(1, 36, 28).to_le_bytes());
    block[28..32].copy_from_slice(
        &DATAGRAM_POINTER_16_BIT_NO_CYCLIC_REDUNDANCY_CHECK_SIGNATURE.to_le_bytes(),
    );
    block[32..34].copy_from_slice(&16u16.to_le_bytes());
    assert_eq!(
        TransferBlock16Bit::parse(&block),
        Err(TransferBlock16BitError::DatagramPointerLength {
            offset_bytes: 28,
            length_bytes: 16
        })
    );
}

#[test]
fn a_datagram_that_ends_at_the_block_length_is_inside() {
    let mut block = ONE_FRAME;
    block[22] = 4;
    block[28..32].copy_from_slice(&[0xaa, 0xbb, 0xcc, 0xdd]);
    let datagrams: Vec<_> = TransferBlock16Bit::parse(&block)
        .unwrap()
        .datagrams()
        .collect();
    assert_eq!(datagrams.len(), 1);
    assert_eq!(datagrams[0].bytes(), [0xaa, 0xbb, 0xcc, 0xdd]);
}

#[test]
fn a_datagram_pointer_that_ends_at_the_block_length_lacks_its_terminator() {
    // A pointer of sixteen bytes at 12 ends at 28, the block's own length, and its first entry is
    // the zero entry: four bytes short of the end the pointer names.
    let mut block = [0u8; 28];
    block[..12].copy_from_slice(&TransferHeader16Bit::new(1, 28, 12).to_le_bytes());
    block[12..16].copy_from_slice(
        &DATAGRAM_POINTER_16_BIT_NO_CYCLIC_REDUNDANCY_CHECK_SIGNATURE.to_le_bytes(),
    );
    block[16..18].copy_from_slice(&16u16.to_le_bytes());
    assert_eq!(
        TransferBlock16Bit::parse(&block),
        Err(TransferBlock16BitError::DatagramPointerNotTerminated { offset_bytes: 12 })
    );
}

#[test]
fn a_block_past_255_bytes_reads_its_long_frame_and_its_later_pointer() {
    // Two pointers: the first at 12 names the later one at 292, and its frame is 259 bytes at 28.
    // The later pointer at 292 names a frame at 308. Every offset and length is past 255.
    let mut block = [0u8; 311];
    block[..12].copy_from_slice(&TransferHeader16Bit::new(7, 311, 12).to_le_bytes());
    block[12..16].copy_from_slice(
        &DATAGRAM_POINTER_16_BIT_NO_CYCLIC_REDUNDANCY_CHECK_SIGNATURE.to_le_bytes(),
    );
    block[16..18].copy_from_slice(&16u16.to_le_bytes());
    block[18..20].copy_from_slice(&292u16.to_le_bytes());
    block[20..24].copy_from_slice(&[28, 0, 0x03, 0x01]);
    block[24..28].fill(0);
    block[28..287].copy_from_slice(&[0x5a; 259]);
    block[292..296].copy_from_slice(
        &DATAGRAM_POINTER_16_BIT_NO_CYCLIC_REDUNDANCY_CHECK_SIGNATURE.to_le_bytes(),
    );
    block[296..298].copy_from_slice(&16u16.to_le_bytes());
    block[300..304].copy_from_slice(&[0x34, 0x01, 3, 0]);
    block[304..308].fill(0);
    block[308..311].copy_from_slice(&[0xa1, 0xb2, 0xc3]);
    let datagrams: Vec<_> = TransferBlock16Bit::parse(&block)
        .unwrap()
        .datagrams()
        .collect();
    assert_eq!(datagrams.len(), 2);
    assert_eq!(
        (datagrams[0].offset_bytes(), datagrams[0].length_bytes()),
        (28, 259)
    );
    assert_eq!(datagrams[0].bytes().len(), 259);
    assert_eq!(
        (datagrams[1].offset_bytes(), datagrams[1].length_bytes()),
        (308, 3)
    );
    assert_eq!(datagrams[1].bytes(), [0xa1, 0xb2, 0xc3]);
}

/// The entries of the first pointer in `long_pointer_block`.
const LONG_POINTER_ENTRIES: usize = 62;
/// Where `long_pointer_block` puts its later pointer.
const LATER_POINTER_AT: usize = 272;
/// Where `long_pointer_block` puts its one frame.
const FRAME_AT: usize = 288;

/// The first pointer at 12 is 260 bytes long, with 62 entries that each name the frame at 288,
/// and the zero entry that ends it at its own end. A later pointer of 16 bytes at 272, which
/// the first names, adds one more entry.
fn long_pointer_block() -> [u8; FRAME_AT + 3] {
    const ENTRIES: usize = LONG_POINTER_ENTRIES;
    let mut block = [0u8; FRAME_AT + 3];
    block[..12]
        .copy_from_slice(&TransferHeader16Bit::new(0, (FRAME_AT + 3) as u16, 12).to_le_bytes());
    block[12..16].copy_from_slice(
        &DATAGRAM_POINTER_16_BIT_NO_CYCLIC_REDUNDANCY_CHECK_SIGNATURE.to_le_bytes(),
    );
    block[16..18].copy_from_slice(&260u16.to_le_bytes());
    block[18..20].copy_from_slice(&(LATER_POINTER_AT as u16).to_le_bytes());
    for entry in 0..ENTRIES {
        let at = 20 + entry * 4;
        block[at..at + 2].copy_from_slice(&(FRAME_AT as u16).to_le_bytes());
        block[at + 2..at + 4].copy_from_slice(&3u16.to_le_bytes());
    }
    block[20 + ENTRIES * 4..24 + ENTRIES * 4].fill(0);
    block[LATER_POINTER_AT..LATER_POINTER_AT + 4].copy_from_slice(
        &DATAGRAM_POINTER_16_BIT_NO_CYCLIC_REDUNDANCY_CHECK_SIGNATURE.to_le_bytes(),
    );
    block[LATER_POINTER_AT + 4..LATER_POINTER_AT + 6].copy_from_slice(&16u16.to_le_bytes());
    block[LATER_POINTER_AT + 8..LATER_POINTER_AT + 12].copy_from_slice(&[0x20, 0x01, 3, 0]);
    block[LATER_POINTER_AT + 12..LATER_POINTER_AT + 16].fill(0);
    block[FRAME_AT..].copy_from_slice(&[0x11, 0x22, 0x33]);
    block
}

#[test]
fn a_datagram_pointer_longer_than_255_bytes_is_read_to_its_zero_entry() {
    let block = long_pointer_block();
    let datagrams: Vec<_> = TransferBlock16Bit::parse(&block)
        .unwrap()
        .datagrams()
        .collect();
    assert_eq!(datagrams.len(), LONG_POINTER_ENTRIES + 1);
    assert!(datagrams.iter().all(|datagram| {
        datagram.offset_bytes() as usize == FRAME_AT
            && datagram.length_bytes() == 3
            && datagram.bytes() == [0x11, 0x22, 0x33]
    }));
}

#[test]
fn a_frame_over_the_far_end_of_a_pointer_past_255_bytes_is_refused() {
    // The later pointer names a frame at 268, which lies in the last entry of the 260-byte first
    // pointer: past its first 255 bytes, so only the length's high byte reaches it.
    let mut block = long_pointer_block();
    block[LATER_POINTER_AT + 8..LATER_POINTER_AT + 12].copy_from_slice(&[12, 1, 3, 0]);
    assert_eq!(
        TransferBlock16Bit::parse(&block),
        Err(TransferBlock16BitError::DatagramOverlapsPointer {
            offset_bytes: 268,
            pointer_offset_bytes: 12
        })
    );
}

#[test]
fn a_chain_to_a_datagram_pointer_past_255_bytes_reads_it() {
    // The first pointer at 12 names the later one at 260, whose 260 bytes carry 62 more entries.
    const ENTRIES: usize = 62;
    const LATER_POINTER_AT: usize = 260;
    const FRAME_AT: usize = 520;
    let mut block = [0u8; FRAME_AT + 3];
    block[..12]
        .copy_from_slice(&TransferHeader16Bit::new(0, (FRAME_AT + 3) as u16, 12).to_le_bytes());
    block[12..16].copy_from_slice(
        &DATAGRAM_POINTER_16_BIT_NO_CYCLIC_REDUNDANCY_CHECK_SIGNATURE.to_le_bytes(),
    );
    block[16..18].copy_from_slice(&16u16.to_le_bytes());
    block[18..20].copy_from_slice(&(LATER_POINTER_AT as u16).to_le_bytes());
    block[20..24].copy_from_slice(&[28, 0, 3, 0]);
    block[24..28].fill(0);
    block[28..31].copy_from_slice(&[0x44, 0x55, 0x66]);
    block[LATER_POINTER_AT..LATER_POINTER_AT + 4].copy_from_slice(
        &DATAGRAM_POINTER_16_BIT_NO_CYCLIC_REDUNDANCY_CHECK_SIGNATURE.to_le_bytes(),
    );
    block[LATER_POINTER_AT + 4..LATER_POINTER_AT + 6].copy_from_slice(&260u16.to_le_bytes());
    for entry in 0..ENTRIES {
        let at = LATER_POINTER_AT + 8 + entry * 4;
        block[at..at + 2].copy_from_slice(&(FRAME_AT as u16).to_le_bytes());
        block[at + 2..at + 4].copy_from_slice(&3u16.to_le_bytes());
    }
    block[LATER_POINTER_AT + 8 + ENTRIES * 4..LATER_POINTER_AT + 12 + ENTRIES * 4].fill(0);
    block[FRAME_AT..].copy_from_slice(&[0x77, 0x88, 0x99]);
    let datagrams: Vec<_> = TransferBlock16Bit::parse(&block)
        .unwrap()
        .datagrams()
        .collect();
    assert_eq!(datagrams.len(), 1 + ENTRIES);
    assert_eq!(datagrams[0].bytes(), [0x44, 0x55, 0x66]);
    assert_eq!(datagrams[1].bytes(), [0x77, 0x88, 0x99]);
    assert_eq!(datagrams[ENTRIES].bytes(), [0x77, 0x88, 0x99]);
}

#[test]
fn a_built_block_reads_back_with_its_frames() {
    let mut block = [0u8; 64];
    let written = build_transfer_block_16_bit(
        &mut block,
        9,
        &[&[1, 2, 3], &[4, 5, 6, 7, 8]],
        BlockLayout::FOUR_BYTES,
    )
    .unwrap();
    assert_eq!(written, 41);
    let transfer = TransferBlock16Bit::parse(&block[..written]).unwrap();
    assert_eq!(transfer.header().sequence(), 9);
    assert_eq!(transfer.header().block_length_bytes(), 41);
    let frames: Vec<_> = transfer.datagrams().map(|d| d.bytes()).collect();
    assert_eq!(frames, [&[1, 2, 3][..], &[4, 5, 6, 7, 8][..]]);
    // Each frame starts on a four-byte boundary, and the gaps are zero.
    let offsets: Vec<_> = transfer.datagrams().map(|d| d.offset_bytes()).collect();
    assert_eq!(offsets, [32, 36]);
    assert_eq!(block[35], 0);
}

#[test]
fn the_block_ends_with_its_last_frame() {
    let mut block = [0u8; 64];
    let written =
        build_transfer_block_16_bit(&mut block, 0, &[&[1]], BlockLayout::FOUR_BYTES).unwrap();
    assert_eq!(written, 29);
    assert_eq!(
        TransferBlock16Bit::parse(&block[..written])
            .unwrap()
            .header()
            .block_length_bytes(),
        29
    );
}

#[test]
fn the_builder_places_each_frame_and_the_pointer_as_the_layout_asks() {
    // Divisor 16, remainder 2, pointer alignment 16: the pointer at 16, 8 + 3 * 4 = 20 bytes long,
    // so it ends at 36; the frames at 50 (16 * 3 + 2) and 66 (16 * 4 + 2).
    let layout = BlockLayout::new(16, 2, 16).unwrap();
    let mut block = [0xffu8; 96];
    let written =
        build_transfer_block_16_bit(&mut block, 1, &[&[1, 2, 3], &[4, 5]], layout).unwrap();
    assert_eq!(written, 68);
    let transfer = TransferBlock16Bit::parse(&block[..written]).unwrap();
    assert_eq!(transfer.header().datagram_pointer_offset_bytes(), 16);
    let offsets: Vec<_> = transfer.datagrams().map(|d| d.offset_bytes()).collect();
    assert_eq!(offsets, [50, 66]);
    let frames: Vec<_> = transfer.datagrams().map(|d| d.bytes()).collect();
    assert_eq!(frames, [&[1, 2, 3][..], &[4, 5][..]]);
    assert!(block[12..16] == [0; 4] && block[36..50].iter().all(|byte| *byte == 0));
    assert!(block[53..66].iter().all(|byte| *byte == 0));
}

#[test]
fn a_layout_the_specification_does_not_allow_is_refused() {
    use std::string::ToString;
    for (divisor, remainder, pointer_alignment) in [
        (0, 0, 4),
        (2, 0, 4),
        (6, 0, 4),
        (4, 4, 4),
        (4, 0, 2),
        (4, 0, 12),
    ] {
        assert_eq!(
            BlockLayout::new(divisor, remainder, pointer_alignment),
            Err(TransferBlock16BitBuildError::UnusableLayout {
                divisor_bytes: divisor,
                remainder_bytes: remainder,
                pointer_alignment_bytes: pointer_alignment,
            })
        );
    }
    assert_eq!(BlockLayout::new(4, 0, 4), Ok(BlockLayout::FOUR_BYTES));
    assert_eq!(
        TransferBlock16BitBuildError::UnusableLayout {
            divisor_bytes: 6,
            remainder_bytes: 0,
            pointer_alignment_bytes: 4
        }
        .to_string(),
        "divisor 6, remainder 0 and pointer alignment 4 are no transfer block layout"
    );
}

#[test]
fn the_builder_accepts_a_buffer_of_exactly_the_block() {
    let mut block = [0u8; 29];
    assert_eq!(
        build_transfer_block_16_bit(&mut block, 0, &[&[1]], BlockLayout::FOUR_BYTES),
        Ok(29)
    );
}

#[test]
fn the_builder_aligns_every_frame_but_the_last() {
    let mut block = [0u8; 64];
    let written = build_transfer_block_16_bit(
        &mut block,
        0,
        &[&[1, 2, 3, 4, 5], &[6, 7, 8]],
        BlockLayout::FOUR_BYTES,
    )
    .unwrap();
    assert_eq!(written, 43);
    let transfer = TransferBlock16Bit::parse(&block[..written]).unwrap();
    let offsets: Vec<_> = transfer
        .datagrams()
        .map(|datagram| datagram.offset_bytes())
        .collect();
    assert_eq!(offsets, [32, 40]);
}

#[test]
fn the_builder_refuses_a_frame_longer_than_an_offset_can_name() {
    extern crate std;
    let frame = std::vec![0u8; 65_536];
    let mut block = std::vec![0u8; 70_000];
    assert_eq!(
        build_transfer_block_16_bit(&mut block, 0, &[&frame], BlockLayout::FOUR_BYTES),
        Err(TransferBlock16BitBuildError::DatagramTooLong {
            length_bytes: 65_536
        })
    );
}

#[test]
fn the_builder_zeroes_the_padding_over_a_dirty_buffer() {
    let mut block = [0xffu8; 64];
    let written =
        build_transfer_block_16_bit(&mut block, 0, &[&[1, 2, 3]], BlockLayout::FOUR_BYTES).unwrap();
    assert_eq!(written, 31);
    // The pointer's 16 bytes end at 28, where the frame sits; the bytes after the block are not
    // the builder's.
    assert_eq!(block[18..20], [0, 0]);
    assert_eq!(block[24..32], [0, 0, 0, 0, 1, 2, 3, 0xff]);
}

#[test]
fn the_builder_refuses_a_block_past_a_16_bit_length() {
    // Two frames of 40000 bytes each: neither is too long, and together they overrun the block.
    let frame = std::vec![0u8; 40_000];
    let mut block = [0u8; 1];
    assert_eq!(
        build_transfer_block_16_bit(&mut block, 0, &[&frame, &frame], BlockLayout::FOUR_BYTES),
        Err(TransferBlock16BitBuildError::BlockTooLong)
    );
    // A frame of exactly 65535 bytes fits an offset, and the block that holds it does not fit.
    let frame = std::vec![0u8; 65_535];
    let mut block = std::vec![0u8; 70_000];
    assert_eq!(
        build_transfer_block_16_bit(&mut block, 0, &[&frame], BlockLayout::FOUR_BYTES),
        Err(TransferBlock16BitBuildError::BlockTooLong)
    ); // A frame that ends the block at exactly 65535 bytes, the most a block length names, fits.
    let frame = std::vec![0u8; 65_535 - 28];
    assert_eq!(
        build_transfer_block_16_bit(&mut block, 0, &[&frame], BlockLayout::FOUR_BYTES),
        Ok(65_535)
    );
}

#[test]
fn the_builder_refuses_more_datagrams_than_a_pointer_can_name() {
    // 16379 entries need a pointer of 65528 bytes, so the data would start past 65535.
    let frame = [0u8; 1];
    let datagrams = std::vec![&frame[..]; 16_379];
    let mut block = [0u8; 1];
    assert_eq!(
        build_transfer_block_16_bit(&mut block, 0, &datagrams, BlockLayout::FOUR_BYTES),
        Err(TransferBlock16BitBuildError::TooManyDatagrams { count: 16_379 })
    );
}

#[test]
fn the_builder_refuses_what_a_block_cannot_hold() {
    let mut block = [0u8; 64];
    assert_eq!(
        build_transfer_block_16_bit(&mut block, 0, &[], BlockLayout::FOUR_BYTES),
        Err(TransferBlock16BitBuildError::NoDatagrams)
    );
    assert_eq!(
        build_transfer_block_16_bit(&mut block, 0, &[&[]], BlockLayout::FOUR_BYTES),
        Err(TransferBlock16BitBuildError::EmptyDatagram { index: 0 })
    );
    assert_eq!(
        build_transfer_block_16_bit(&mut block[..20], 0, &[&[1, 2, 3]], BlockLayout::FOUR_BYTES),
        Err(TransferBlock16BitBuildError::BufferTooSmall {
            needed_bytes: 31,
            buffer_length_bytes: 20
        })
    );
}

#[test]
fn the_reader_refusals_print_one_line_each() {
    extern crate std;
    use std::string::ToString;
    assert_eq!(
        TransferBlock16BitError::WrongLength {
            received_length_bytes: 11,
            needed_bytes: 12
        }
        .to_string(),
        "a transfer block of 11 bytes, not 12"
    );
    assert_eq!(
        TransferBlock16BitError::NotATransferBlock16Bit.to_string(),
        "not a 16-bit NCM transfer block"
    );
    assert_eq!(
        TransferBlock16BitError::LengthOutsideBlock {
            block_length_bytes: 40,
            received_length_bytes: 32
        }
        .to_string(),
        "a block length of 40 bytes in a transfer of 32"
    );
    assert_eq!(
        TransferBlock16BitError::DatagramPointerOutsideBlock {
            offset_bytes: 11,
            block_length_bytes: 32
        }
        .to_string(),
        "a datagram pointer at 11 in a block of 32 bytes"
    );
    assert_eq!(
        TransferBlock16BitError::NotADatagramPointer {
            offset_bytes: 12,
            signature: 0x304d_4348
        }
        .to_string(),
        "signature 0x304d4348 at 12 is no datagram pointer"
    );
    assert_eq!(
        TransferBlock16BitError::DatagramPointerLength {
            offset_bytes: 12,
            length_bytes: 12
        }
        .to_string(),
        "a datagram pointer of 12 bytes at 12"
    );
    assert_eq!(
        TransferBlock16BitError::DatagramPointerNotTerminated { offset_bytes: 12 }.to_string(),
        "the datagram pointer at 12 does not end"
    );
    assert_eq!(
        TransferBlock16BitError::DatagramInHeader { offset_bytes: 8 }.to_string(),
        "a datagram at 8 inside the transfer header"
    );
    assert_eq!(
        TransferBlock16BitError::DatagramOverlapsPointer {
            offset_bytes: 20,
            pointer_offset_bytes: 12
        }
        .to_string(),
        "a datagram at 20 over the datagram pointer at 12"
    );
    assert_eq!(
        TransferBlock16BitError::EmptyDatagram { offset_bytes: 28 }.to_string(),
        "a datagram at 28 of no bytes"
    );
    assert_eq!(
        TransferBlock16BitError::DatagramOutsideBlock {
            offset_bytes: 28,
            length_bytes: 5,
            block_length_bytes: 32
        }
        .to_string(),
        "a datagram at 28 of 5 bytes in a block of 32"
    );
    assert_eq!(
        TransferBlock16BitError::DatagramPointerChain {
            from_offset_bytes: 12,
            to_offset_bytes: 12
        }
        .to_string(),
        "a datagram pointer at 12 after one at 12"
    );
}

#[test]
fn the_builder_refusals_print_one_line_each() {
    extern crate std;
    use std::string::ToString;
    assert_eq!(
        TransferBlock16BitBuildError::NoDatagrams.to_string(),
        "no datagrams to put in a transfer block"
    );
    assert_eq!(
        TransferBlock16BitBuildError::TooManyDatagrams { count: 20_000 }.to_string(),
        "20000 datagrams do not fit one transfer block"
    );
    assert_eq!(
        TransferBlock16BitBuildError::EmptyDatagram { index: 2 }.to_string(),
        "datagram 2 of no bytes"
    );
    assert_eq!(
        TransferBlock16BitBuildError::DatagramTooLong {
            length_bytes: 70_000
        }
        .to_string(),
        "a datagram of 70000 bytes is too long"
    );
    assert_eq!(
        TransferBlock16BitBuildError::BlockTooLong.to_string(),
        "the transfer block is too long"
    );
    assert_eq!(
        TransferBlock16BitBuildError::BufferTooSmall {
            needed_bytes: 32,
            buffer_length_bytes: 20
        }
        .to_string(),
        "a block of 32 bytes in a buffer of 20"
    );
}
