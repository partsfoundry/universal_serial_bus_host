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
    let header = Ntb16Header::new(7, 44, 12);
    assert_eq!(header.sequence(), 7);
    assert_eq!(header.block_length(), 44);
    assert_eq!(header.ndp_index(), 12);
    let bytes = header.to_le_bytes();
    assert_eq!(bytes, [0x4e, 0x43, 0x4d, 0x48, 12, 0, 7, 0, 44, 0, 12, 0]);
    assert_eq!(Ntb16Header::parse(&bytes), Ok(header));
}

#[test]
fn the_header_refuses_short_and_foreign_bytes() {
    assert_eq!(
        Ntb16Header::parse(&ONE_FRAME[..11]),
        Err(Ntb16Error::WrongLength {
            received_bytes: 11,
            required_bytes: 12
        })
    );
    let mut foreign = ONE_FRAME;
    foreign[0] = 0x48;
    assert_eq!(Ntb16Header::parse(&foreign), Err(Ntb16Error::NotAnNtb16));
    let mut short_header = ONE_FRAME;
    short_header[4] = 13;
    assert_eq!(
        Ntb16Header::parse(&short_header),
        Err(Ntb16Error::NotAnNtb16)
    );
}

#[test]
fn a_block_reads_back_with_its_frame() {
    let transfer = Ntb16::parse(&ONE_FRAME).unwrap();
    assert_eq!(transfer.header().sequence(), 3);
    assert_eq!(transfer.header().block_length(), 32);
    let datagrams: Vec<_> = transfer.datagrams().collect();
    assert_eq!(datagrams.len(), 1);
    assert_eq!(datagrams[0].offset(), 28);
    assert_eq!(datagrams[0].length(), 3);
    assert_eq!(datagrams[0].bytes(), [0xaa, 0xbb, 0xcc]);
}

#[test]
fn a_zero_block_length_reads_the_transfer() {
    let mut block = ONE_FRAME;
    block[8] = 0;
    block[9] = 0;
    let transfer = Ntb16::parse(&block).unwrap();
    assert_eq!(transfer.header().block_length(), 0);
    assert_eq!(transfer.datagrams().count(), 1);
}

#[test]
fn a_crc_pointer_is_read_the_same_way() {
    let mut block = ONE_FRAME;
    block[12..16].copy_from_slice(&NDP16_CRC_SIGNATURE.to_le_bytes());
    assert_eq!(
        Ntb16::parse(&block)
            .unwrap()
            .datagrams()
            .next()
            .map(|d| d.length()),
        Some(3)
    );
}

#[test]
fn the_datagrams_come_in_order_across_two_pointers() {
    // A header of 12 bytes, two pointers of 16 each at 12 and 28, and two frames at 44 and 48.
    let mut block = [0u8; 52];
    block[..12].copy_from_slice(&Ntb16Header::new(1, 52, 12).to_le_bytes());
    block[12..16].copy_from_slice(&NDP16_NO_CRC_SIGNATURE.to_le_bytes());
    block[16..18].copy_from_slice(&16u16.to_le_bytes());
    block[18..20].copy_from_slice(&28u16.to_le_bytes());
    block[20..24].copy_from_slice(&[44, 0, 3, 0]);
    block[24..28].fill(0);
    block[28..32].copy_from_slice(&NDP16_NO_CRC_SIGNATURE.to_le_bytes());
    block[32..34].copy_from_slice(&16u16.to_le_bytes());
    block[34..36].fill(0);
    block[36..40].copy_from_slice(&[48, 0, 2, 0]);
    block[40..44].fill(0);
    block[44..47].copy_from_slice(&[1, 2, 3]);
    block[48..50].copy_from_slice(&[4, 5]);
    let datagrams: Vec<_> = Ntb16::parse(&block).unwrap().datagrams().collect();
    assert_eq!(datagrams.len(), 2);
    assert_eq!(datagrams[0].bytes(), [1, 2, 3]);
    assert_eq!(datagrams[1].bytes(), [4, 5]);
}

#[test]
fn the_reader_refuses_a_chain_that_does_not_move_on() {
    // The first pointer names a next pointer past the block.
    let mut block = [0u8; 52];
    block[..12].copy_from_slice(&Ntb16Header::new(1, 52, 12).to_le_bytes());
    block[12..16].copy_from_slice(&NDP16_NO_CRC_SIGNATURE.to_le_bytes());
    block[16..18].copy_from_slice(&16u16.to_le_bytes());
    block[18..20].copy_from_slice(&60u16.to_le_bytes());
    block[20..24].copy_from_slice(&[32, 0, 3, 0]);
    block[24..28].fill(0);
    block[32..35].copy_from_slice(&[1, 2, 3]);
    assert_eq!(
        Ntb16::parse(&block),
        Err(Ntb16Error::DataPointerChain { from: 12, to: 60 })
    );
    // The first pointer names a next pointer whose eight bytes end exactly at the block's length.
    let mut block = [0u8; 52];
    block[..12].copy_from_slice(&Ntb16Header::new(1, 52, 12).to_le_bytes());
    block[12..16].copy_from_slice(&NDP16_NO_CRC_SIGNATURE.to_le_bytes());
    block[16..18].copy_from_slice(&16u16.to_le_bytes());
    block[18..20].copy_from_slice(&44u16.to_le_bytes());
    block[20..24].copy_from_slice(&[32, 0, 3, 0]);
    block[24..28].fill(0);
    block[32..35].copy_from_slice(&[1, 2, 3]);
    block[44..48].copy_from_slice(&NDP16_NO_CRC_SIGNATURE.to_le_bytes());
    block[48..50].copy_from_slice(&16u16.to_le_bytes());
    assert_eq!(
        Ntb16::parse(&block),
        Err(Ntb16Error::DatagramPointerLength {
            offset: 44,
            length: 16
        })
    );
}

#[test]
fn the_reader_refuses_each_broken_field() {
    let mut block = ONE_FRAME;
    block[8] = 40;
    assert_eq!(
        Ntb16::parse(&block),
        Err(Ntb16Error::LengthOutsideBlock {
            length: 40,
            block_bytes: 32
        })
    );
    let mut block = ONE_FRAME;
    block[10] = 11;
    assert_eq!(
        Ntb16::parse(&block),
        Err(Ntb16Error::DataPointerOutsideBlock {
            offset: 11,
            block_bytes: 32
        })
    );
    let mut block = ONE_FRAME;
    block[12] = 0x48;
    assert_eq!(
        Ntb16::parse(&block),
        Err(Ntb16Error::NotADatagramPointer {
            offset: 12,
            signature: 0x304d_4348
        })
    );
    let mut block = ONE_FRAME;
    block[16] = 12;
    assert_eq!(
        Ntb16::parse(&block),
        Err(Ntb16Error::DatagramPointerLength {
            offset: 12,
            length: 12
        })
    );
    let mut block = ONE_FRAME;
    block[16] = 32;
    assert_eq!(
        Ntb16::parse(&block),
        Err(Ntb16Error::DatagramPointerLength {
            offset: 12,
            length: 32
        })
    );
    let mut block = ONE_FRAME;
    block[20..24].copy_from_slice(&[28, 0, 3, 0]);
    block[24..28].copy_from_slice(&[28, 0, 3, 0]);
    assert_eq!(
        Ntb16::parse(&block),
        Err(Ntb16Error::DataPointerNotTerminated { offset: 12 })
    );
    let mut block = ONE_FRAME;
    block[20..24].copy_from_slice(&[20, 0, 3, 0]);
    assert_eq!(
        Ntb16::parse(&block),
        Err(Ntb16Error::DatagramBeforePointer {
            index: 20,
            pointer_end: 28
        })
    );
    let mut block = ONE_FRAME;
    block[20..24].copy_from_slice(&[28, 0, 0, 0]);
    assert_eq!(
        Ntb16::parse(&block),
        Err(Ntb16Error::EmptyDatagram { index: 28 })
    );
    let mut block = ONE_FRAME;
    block[20..24].copy_from_slice(&[28, 0, 5, 0]);
    assert_eq!(
        Ntb16::parse(&block),
        Err(Ntb16Error::DatagramOutsideBlock {
            index: 28,
            length: 5,
            block_bytes: 32
        })
    );
    let mut block = ONE_FRAME;
    block[18] = 12;
    assert_eq!(
        Ntb16::parse(&block),
        Err(Ntb16Error::DataPointerChain { from: 12, to: 12 })
    );
}

#[test]
fn a_terminator_before_the_end_of_its_pointer_is_refused() {
    // A pointer of 20 bytes: a frame, the zero entry, and a third entry after it.
    let mut block = [0u8; 36];
    block[..12].copy_from_slice(&Ntb16Header::new(1, 36, 12).to_le_bytes());
    block[12..16].copy_from_slice(&NDP16_NO_CRC_SIGNATURE.to_le_bytes());
    block[16..18].copy_from_slice(&20u16.to_le_bytes());
    block[20..24].copy_from_slice(&[32, 0, 3, 0]);
    block[24..28].fill(0);
    block[28..32].copy_from_slice(&[32, 0, 3, 0]);
    block[32..35].copy_from_slice(&[1, 2, 3]);
    assert_eq!(
        Ntb16::parse(&block),
        Err(Ntb16Error::DataPointerNotTerminated { offset: 12 })
    );
}

#[test]
fn a_built_block_reads_back_with_its_frames() {
    let mut block = [0u8; 64];
    let written = build_ntb16(&mut block, 9, &[&[1, 2, 3], &[4, 5, 6, 7, 8]]).unwrap();
    assert_eq!(written, 44);
    let transfer = Ntb16::parse(&block[..written]).unwrap();
    assert_eq!(transfer.header().sequence(), 9);
    assert_eq!(transfer.header().block_length(), 44);
    let frames: Vec<_> = transfer.datagrams().map(|d| d.bytes()).collect();
    assert_eq!(frames, [&[1, 2, 3][..], &[4, 5, 6, 7, 8][..]]);
    // Each frame starts on a four-byte boundary, and the gaps are zero.
    let offsets: Vec<_> = transfer.datagrams().map(|d| d.offset()).collect();
    assert_eq!(offsets, [32, 36]);
    assert!(block[35] == 0 && block[41..44] == [0; 3]);
}

#[test]
fn the_builder_pads_the_last_frame_and_answers_the_padded_length() {
    let mut block = [0u8; 64];
    let written = build_ntb16(&mut block, 0, &[&[1]]).unwrap();
    assert_eq!(written, 32);
    assert_eq!(
        Ntb16::parse(&block[..written])
            .unwrap()
            .header()
            .block_length(),
        32
    );
}

#[test]
fn the_builder_accepts_a_buffer_of_exactly_the_block() {
    let mut block = [0u8; 32];
    assert_eq!(build_ntb16(&mut block, 0, &[&[1]]), Ok(32));
}

#[test]
fn the_builder_aligns_every_frame_but_the_last() {
    let mut block = [0u8; 64];
    let written = build_ntb16(&mut block, 0, &[&[1, 2, 3, 4, 5], &[6, 7, 8]]).unwrap();
    assert_eq!(written, 44);
    let transfer = Ntb16::parse(&block[..written]).unwrap();
    let offsets: Vec<_> = transfer
        .datagrams()
        .map(|datagram| datagram.offset())
        .collect();
    assert_eq!(offsets, [32, 40]);
}

#[test]
fn the_builder_refuses_a_frame_longer_than_an_offset_can_name() {
    extern crate std;
    let frame = std::vec![0u8; 65_536];
    let mut block = std::vec![0u8; 70_000];
    assert_eq!(
        build_ntb16(&mut block, 0, &[&frame]),
        Err(Ntb16BuildError::DatagramTooLong {
            length_bytes: 65_536
        })
    );
}

#[test]
fn the_builder_refuses_what_a_block_cannot_hold() {
    let mut block = [0u8; 64];
    assert_eq!(
        build_ntb16(&mut block, 0, &[]),
        Err(Ntb16BuildError::NoDatagrams)
    );
    assert_eq!(
        build_ntb16(&mut block, 0, &[&[]]),
        Err(Ntb16BuildError::EmptyDatagram { index: 0 })
    );
    assert_eq!(
        build_ntb16(&mut block[..20], 0, &[&[1, 2, 3]]),
        Err(Ntb16BuildError::BufferTooSmall {
            required_bytes: 32,
            buffer_bytes: 20
        })
    );
}

#[test]
fn the_reader_refusals_print_one_line_each() {
    extern crate std;
    use std::string::ToString;
    assert_eq!(
        Ntb16Error::WrongLength {
            received_bytes: 11,
            required_bytes: 12
        }
        .to_string(),
        "a transfer block of 11 bytes, not 12"
    );
    assert_eq!(
        Ntb16Error::NotAnNtb16.to_string(),
        "not a 16-bit NCM transfer block"
    );
    assert_eq!(
        Ntb16Error::LengthOutsideBlock {
            length: 40,
            block_bytes: 32
        }
        .to_string(),
        "a block length of 40 bytes in a block of 32"
    );
    assert_eq!(
        Ntb16Error::DataPointerOutsideBlock {
            offset: 11,
            block_bytes: 32
        }
        .to_string(),
        "a datagram pointer at 11 in a block of 32 bytes"
    );
    assert_eq!(
        Ntb16Error::NotADatagramPointer {
            offset: 12,
            signature: 0x304d_4348
        }
        .to_string(),
        "signature 0x304d4348 at 12 is no datagram pointer"
    );
    assert_eq!(
        Ntb16Error::DatagramPointerLength {
            offset: 12,
            length: 12
        }
        .to_string(),
        "a datagram pointer of 12 bytes at 12"
    );
    assert_eq!(
        Ntb16Error::DataPointerNotTerminated { offset: 12 }.to_string(),
        "the datagram pointer at 12 does not end"
    );
    assert_eq!(
        Ntb16Error::DatagramBeforePointer {
            index: 20,
            pointer_end: 28
        }
        .to_string(),
        "a datagram at 20 before the pointer's end at 28"
    );
    assert_eq!(
        Ntb16Error::EmptyDatagram { index: 28 }.to_string(),
        "a datagram at 28 of no bytes"
    );
    assert_eq!(
        Ntb16Error::DatagramOutsideBlock {
            index: 28,
            length: 5,
            block_bytes: 32
        }
        .to_string(),
        "a datagram at 28 of 5 bytes in a block of 32"
    );
    assert_eq!(
        Ntb16Error::DataPointerChain { from: 12, to: 12 }.to_string(),
        "a datagram pointer at 12 after one at 12"
    );
}

#[test]
fn the_builder_refusals_print_one_line_each() {
    extern crate std;
    use std::string::ToString;
    assert_eq!(
        Ntb16BuildError::NoDatagrams.to_string(),
        "no datagrams to put in a transfer block"
    );
    assert_eq!(
        Ntb16BuildError::TooManyDatagrams { count: 20_000 }.to_string(),
        "20000 datagrams do not fit one transfer block"
    );
    assert_eq!(
        Ntb16BuildError::EmptyDatagram { index: 2 }.to_string(),
        "datagram 2 of no bytes"
    );
    assert_eq!(
        Ntb16BuildError::DatagramTooLong {
            length_bytes: 70_000
        }
        .to_string(),
        "a datagram of 70000 bytes is too long"
    );
    assert_eq!(
        Ntb16BuildError::BlockTooLong.to_string(),
        "the transfer block is too long"
    );
    assert_eq!(
        Ntb16BuildError::BufferTooSmall {
            required_bytes: 32,
            buffer_bytes: 20
        }
        .to_string(),
        "a block of 32 bytes in a buffer of 20"
    );
}
