//! **The 16-bit transfer block of the network control model** (USB Communications Class Subclass
//! Specification for Network Control Model Devices 1.0, called NCM 1.0 below, section 3).
//!
//! NCM packs Ethernet frames into a transfer block. The block opens with a transfer header
//! ([`TransferHeader16Bit`](crate::ethernet_device::transfer_block_16_bit::TransferHeader16Bit), NCM 1.0 section 3.2.1), which names the block's length and the offset of
//! the first datagram pointer. Each datagram pointer ([`TransferBlock16Bit`](crate::ethernet_device::transfer_block_16_bit::TransferBlock16Bit) reads the chain of them)
//! lists the frames in the block: an offset and a length for each, then a zero pair (NCM 1.0
//! section 3.3.1).
//!
//! - [`TransferBlock16Bit::parse`](crate::ethernet_device::transfer_block_16_bit::TransferBlock16Bit::parse) reads a block a device sent and answers [`Datagram`](crate::ethernet_device::transfer_block_16_bit::Datagram)s over its
//!   frames.
//! - [`build_transfer_block_16_bit`](crate::ethernet_device::transfer_block_16_bit::build_transfer_block_16_bit) lays a block out for the host to send, from the frames the caller
//!   holds.
//!
//! The blocks are the transport; the frames inside them, their Ethernet headers and the
//! encapsulated commands of NCM 1.0 section 6 are the caller's. A datagram pointer may name a
//! cyclic redundancy check (CRC) on each frame, which the pointer's signature says.

/// How many bytes a 16-bit transfer header holds: the signature, its length, the sequence
/// number, the block length and the offset of the first datagram pointer (NCM 1.0 section 3.2.1).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "NTH16")]
pub const TRANSFER_HEADER_16_BIT_BYTES: usize = 12;
/// How many bytes a datagram pointer holds before its entries: a signature, its length and the
/// offset of the next pointer (NCM 1.0 section 3.3.1).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "NDP16")]
pub const DATAGRAM_POINTER_16_BIT_HEADER_BYTES: usize = 8;
/// How many bytes one datagram pointer entry holds: an offset and a length (NCM 1.0 section
/// 3.3.1).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "NDP16")]
pub const DATAGRAM_POINTER_16_BIT_ENTRY_BYTES: usize = 4;
/// The shortest datagram pointer: its header, one entry and the zero entry that ends it (NCM 1.0
/// section 3.3.1).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "NDP16")]
pub const DATAGRAM_POINTER_16_BIT_MINIMUM_BYTES: usize = 16;
/// The signature of a 16-bit transfer header, `NCMH` in little-endian order (NCM 1.0 section
/// 3.2.1).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "NTH16_SIGNATURE")]
#[doc(alias = "NCMH")]
pub const TRANSFER_HEADER_16_BIT_SIGNATURE: u32 = 0x484d_434e;
/// The signature of a datagram pointer whose datagrams carry no CRC, `NCM0` (NCM 1.0 section
/// 3.3.1).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "NDP16_NOCRC_SIGNATURE")]
#[doc(alias = "NCM0")]
pub const DATAGRAM_POINTER_16_BIT_NO_CYCLIC_REDUNDANCY_CHECK_SIGNATURE: u32 = 0x304d_434e;
/// The signature of a datagram pointer whose datagrams end in a CRC, `NCM1` (NCM 1.0 section
/// 3.3.1).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "NDP16_CRC_SIGNATURE")]
#[doc(alias = "NCM1")]
pub const DATAGRAM_POINTER_16_BIT_CYCLIC_REDUNDANCY_CHECK_SIGNATURE: u32 = 0x314d_434e;

/// **Why bytes are not a 16-bit transfer block.** Each names the field that broke the rule.
///
/// A later release may add a refusal, or a field to one, so a `match` on it ends in a wildcard
/// arm and a pattern on a variant's fields ends in `..`.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum TransferBlock16BitError {
    /// Fewer bytes than the structure holds.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    WrongLength {
        /// How many bytes there were.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        received_length_bytes: usize,
        /// How many the structure holds.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        needed_bytes: usize,
    },
    /// A signature or header length the specification does not define.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    NotATransferBlock16Bit,
    /// `wBlockLength` below the header's length or above the transfer.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    LengthOutsideBlock {
        /// (`block_length_bytes`, `wBlockLength` in NCM 1.0 section 3.2.1): the block's length.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        #[doc(alias = "wBlockLength")]
        block_length_bytes: u16,
        /// How many bytes the transfer holds.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        received_length_bytes: usize,
    },
    /// `wNdpIndex` unaligned, before the end of the header, or past the block.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    DatagramPointerOutsideBlock {
        /// (`offset_bytes`, `wNdpIndex` in NCM 1.0 section 3.2.1): the first pointer's offset.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        #[doc(alias = "wNdpIndex")]
        offset_bytes: u16,
        /// How many bytes the block holds.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        block_length_bytes: usize,
    },
    /// A datagram pointer whose signature is neither `NCM0` nor `NCM1`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    NotADatagramPointer {
        /// The pointer's offset in the block.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        offset_bytes: u16,
        /// The signature read there.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        signature: u32,
    },
    /// A datagram pointer length below 16, unaligned, or past the block.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    DatagramPointerLength {
        /// The pointer's offset in the block.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        offset_bytes: u16,
        /// (`length_bytes`, `wLength` in NCM 1.0 section 3.3.1): the pointer's length.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        #[doc(alias = "wLength")]
        length_bytes: u16,
    },
    /// A datagram pointer with no zero entry to end its list.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    DatagramPointerNotTerminated {
        /// The pointer's offset in the block.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        offset_bytes: u16,
    },
    /// A datagram that starts inside the transfer header.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    DatagramInHeader {
        /// The datagram's offset.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        offset_bytes: u16,
    },
    /// A datagram that shares a byte with a datagram pointer of the block, its own or another in
    /// the chain.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    DatagramOverlapsPointer {
        /// The datagram's offset.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        offset_bytes: u16,
        /// The offset of the pointer it overlaps.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        pointer_offset_bytes: u16,
    },
    /// A datagram of no bytes, other than the zero entry that ends the list.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    EmptyDatagram {
        /// The datagram's offset.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        offset_bytes: u16,
    },
    /// A datagram that ends past the block's `wBlockLength`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    DatagramOutsideBlock {
        /// The datagram's offset.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        offset_bytes: u16,
        /// (`length_bytes`, `wDatagramLength` in NCM 1.0 section 3.3.1): the datagram's length.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        #[doc(alias = "wDatagramLength")]
        length_bytes: u16,
        /// How many bytes the block holds.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        block_length_bytes: usize,
    },
    /// A next-pointer offset that does not lie past the end of the pointer naming it.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    DatagramPointerChain {
        /// The pointer the chain came from.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        from_offset_bytes: u16,
        /// The next pointer it names.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        to_offset_bytes: u16,
    },
}

/// One line in lower case with no closing period, naming the field that broke the rule.
impl core::fmt::Display for TransferBlock16BitError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::WrongLength {
                received_length_bytes,
                needed_bytes,
            } => write!(
                f,
                "a transfer block of {received_length_bytes} bytes, not {needed_bytes}"
            ),
            Self::NotATransferBlock16Bit => f.write_str("not a 16-bit NCM transfer block"),
            Self::LengthOutsideBlock {
                block_length_bytes,
                received_length_bytes,
            } => write!(
                f,
                "a block length of {block_length_bytes} bytes in a transfer of \
                 {received_length_bytes}"
            ),
            Self::DatagramPointerOutsideBlock {
                offset_bytes,
                block_length_bytes,
            } => write!(
                f,
                "a datagram pointer at {offset_bytes} in a block of {block_length_bytes} bytes"
            ),
            Self::NotADatagramPointer {
                offset_bytes,
                signature,
            } => write!(
                f,
                "signature {signature:#010x} at {offset_bytes} is no datagram pointer"
            ),
            Self::DatagramPointerLength {
                offset_bytes,
                length_bytes,
            } => write!(
                f,
                "a datagram pointer of {length_bytes} bytes at {offset_bytes}"
            ),
            Self::DatagramPointerNotTerminated { offset_bytes } => {
                write!(f, "the datagram pointer at {offset_bytes} does not end")
            }
            Self::DatagramInHeader { offset_bytes } => {
                write!(f, "a datagram at {offset_bytes} inside the transfer header")
            }
            Self::DatagramOverlapsPointer {
                offset_bytes,
                pointer_offset_bytes,
            } => write!(
                f,
                "a datagram at {offset_bytes} over the datagram pointer at {pointer_offset_bytes}"
            ),
            Self::EmptyDatagram { offset_bytes } => {
                write!(f, "a datagram at {offset_bytes} of no bytes")
            }
            Self::DatagramOutsideBlock {
                offset_bytes,
                length_bytes,
                block_length_bytes,
            } => write!(
                f,
                "a datagram at {offset_bytes} of {length_bytes} bytes in a block of \
                 {block_length_bytes}"
            ),
            Self::DatagramPointerChain {
                from_offset_bytes,
                to_offset_bytes,
            } => write!(
                f,
                "a datagram pointer at {to_offset_bytes} after one at {from_offset_bytes}"
            ),
        }
    }
}

impl core::error::Error for TransferBlock16BitError {}

/// **Why frames are not a transfer block.** Each names the value that did not fit.
///
/// A later release may add a refusal, so a `match` on it ends in a wildcard arm.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum TransferBlock16BitBuildError {
    /// No datagrams: a block carries at least one frame.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    NoDatagrams,
    /// More datagrams than a 16-bit block can name.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    TooManyDatagrams {
        /// How many were asked for.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        count: usize,
    },
    /// A datagram of no bytes.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    EmptyDatagram {
        /// The datagram's place in the list.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        index: usize,
    },
    /// A datagram longer than a 16-bit offset can name.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    DatagramTooLong {
        /// The datagram's length in bytes.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        length_bytes: usize,
    },
    /// A block that does not fit a 16-bit length.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    BlockTooLong,
    /// A buffer too short for the block that the frames need.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    BufferTooSmall {
        /// How many bytes the block needs.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        needed_bytes: usize,
        /// How many the buffer holds.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        buffer_length_bytes: usize,
    },
    /// A layout whose divisor or pointer alignment is not a power of two of at least 4, or whose
    /// remainder is not below its divisor.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    UnusableLayout {
        /// `wNdpOutDivisor`.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        divisor_bytes: u16,
        /// `wNdpOutPayloadRemainder`.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        remainder_bytes: u16,
        /// `wNdpOutAlignment`.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        pointer_alignment_bytes: u16,
    },
}

/// One line in lower case with no closing period, naming the value that did not fit.
impl core::fmt::Display for TransferBlock16BitBuildError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::NoDatagrams => f.write_str("no datagrams to put in a transfer block"),
            Self::TooManyDatagrams { count } => {
                write!(f, "{count} datagrams do not fit one transfer block")
            }
            Self::EmptyDatagram { index } => {
                write!(f, "datagram {index} of no bytes")
            }
            Self::DatagramTooLong { length_bytes } => {
                write!(f, "a datagram of {length_bytes} bytes is too long")
            }
            Self::BlockTooLong => f.write_str("the transfer block is too long"),
            Self::BufferTooSmall {
                needed_bytes,
                buffer_length_bytes,
            } => write!(
                f,
                "a block of {needed_bytes} bytes in a buffer of {buffer_length_bytes}"
            ),
            Self::UnusableLayout {
                divisor_bytes,
                remainder_bytes,
                pointer_alignment_bytes,
            } => write!(
                f,
                "divisor {divisor_bytes}, remainder {remainder_bytes} and pointer alignment \
                 {pointer_alignment_bytes} are no transfer block layout"
            ),
        }
    }
}

impl core::error::Error for TransferBlock16BitBuildError {}

/// **The transfer header of a 16-bit transfer block** (NCM 1.0 section 3.2.1). Only
/// [`TransferHeader16Bit::new`] and [`TransferHeader16Bit::parse`] build one.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[doc(alias = "NTH16")]
pub struct TransferHeader16Bit {
    /// `wSequence`: the block's sequence number.
    sequence: u16,
    /// (`block_length_bytes`, `wBlockLength` in NCM 1.0 section 3.2.1): the block's length on the
    /// wire, padding included, or 0 for a block that a short packet ends.
    block_length_bytes: u16,
    /// `wNdpIndex`: the offset of the first datagram pointer.
    datagram_pointer_offset_bytes: u16,
}

impl TransferHeader16Bit {
    /// Build the header of a block of `block_length_bytes` bytes, with sequence number `sequence`,
    /// whose first datagram pointer is at `datagram_pointer_offset_bytes`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn new(
        sequence: u16,
        block_length_bytes: u16,
        datagram_pointer_offset_bytes: u16,
    ) -> TransferHeader16Bit {
        TransferHeader16Bit {
            sequence,
            block_length_bytes,
            datagram_pointer_offset_bytes,
        }
    }

    /// Read the twelve bytes of a transfer header.
    ///
    /// # Errors
    ///
    /// [`TransferBlock16BitError::WrongLength`] below twelve bytes, and
    /// [`TransferBlock16BitError::NotATransferBlock16Bit`] for another signature or a header length other
    /// than 12.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::ethernet_device::transfer_block_16_bit::TransferHeader16Bit;
    ///
    /// let header = TransferHeader16Bit::parse(&[
    ///     0x4e, 0x43, 0x4d, 0x48, 12, 0, 7, 0, 44, 0, 12, 0,
    /// ]).unwrap();
    /// assert_eq!(
    ///     (
    ///         header.sequence(),
    ///         header.block_length_bytes(),
    ///         header.datagram_pointer_offset_bytes(),
    ///     ),
    ///     (7, 44, 12)
    /// );
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn parse(bytes: &[u8]) -> Result<TransferHeader16Bit, TransferBlock16BitError> {
        if bytes.len() < TRANSFER_HEADER_16_BIT_BYTES {
            return Err(TransferBlock16BitError::WrongLength {
                received_length_bytes: bytes.len(),
                needed_bytes: TRANSFER_HEADER_16_BIT_BYTES,
            });
        }
        let signature = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        let header_length = u16::from_le_bytes([bytes[4], bytes[5]]);
        if signature != TRANSFER_HEADER_16_BIT_SIGNATURE
            || header_length != TRANSFER_HEADER_16_BIT_BYTES as u16
        {
            return Err(TransferBlock16BitError::NotATransferBlock16Bit);
        }
        Ok(TransferHeader16Bit {
            sequence: u16::from_le_bytes([bytes[6], bytes[7]]),
            block_length_bytes: u16::from_le_bytes([bytes[8], bytes[9]]),
            datagram_pointer_offset_bytes: u16::from_le_bytes([bytes[10], bytes[11]]),
        })
    }

    /// `wSequence`: the block's sequence number.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn sequence(&self) -> u16 {
        self.sequence
    }

    /// `wBlockLength`: the block's length on the wire, padding included, or 0 for a block that a
    /// short packet ends.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "wBlockLength")]
    #[must_use]
    pub const fn block_length_bytes(&self) -> u16 {
        self.block_length_bytes
    }

    /// `wNdpIndex`: the offset of the first datagram pointer.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "wNdpIndex")]
    #[must_use]
    pub const fn datagram_pointer_offset_bytes(&self) -> u16 {
        self.datagram_pointer_offset_bytes
    }

    /// The twelve bytes of a transfer header.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn to_le_bytes(&self) -> [u8; TRANSFER_HEADER_16_BIT_BYTES] {
        let [signature_0, signature_1, signature_2, signature_3] =
            TRANSFER_HEADER_16_BIT_SIGNATURE.to_le_bytes();
        let [header_0, header_1] = (TRANSFER_HEADER_16_BIT_BYTES as u16).to_le_bytes();
        let [sequence_0, sequence_1] = self.sequence.to_le_bytes();
        let [block_0, block_1] = self.block_length_bytes.to_le_bytes();
        let [index_0, index_1] = self.datagram_pointer_offset_bytes.to_le_bytes();
        [
            signature_0,
            signature_1,
            signature_2,
            signature_3,
            header_0,
            header_1,
            sequence_0,
            sequence_1,
            block_0,
            block_1,
            index_0,
            index_1,
        ]
    }
}

/// **One datagram of a transfer block**: a frame at an offset in the block.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Datagram<'a> {
    /// `wDatagramIndex`: the datagram's offset in its block.
    offset_bytes: u16,
    /// `wDatagramLength`: the datagram's length.
    length_bytes: u16,
    /// The datagram itself.
    bytes: &'a [u8],
}

impl<'a> Datagram<'a> {
    /// (`offset_bytes`, `wDatagramIndex` in NCM 1.0 section 3.3.1): the datagram's offset in its
    /// block, as the datagram pointer names it.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "wDatagramIndex")]
    #[must_use]
    pub const fn offset_bytes(&self) -> u16 {
        self.offset_bytes
    }

    /// (`length_bytes`, `wDatagramLength` in NCM 1.0 section 3.3.1): the datagram's length.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "wDatagramLength")]
    #[must_use]
    pub const fn length_bytes(&self) -> u16 {
        self.length_bytes
    }

    /// The datagram's bytes.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn bytes(&self) -> &'a [u8] {
        self.bytes
    }
}

/// **A 16-bit transfer block read from a device** (NCM 1.0 section 3). Only
/// [`TransferBlock16Bit::parse`] builds one, so every datagram it answers lies inside the block.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[doc(alias = "NTB16")]
pub struct TransferBlock16Bit<'a> {
    /// The block itself.
    block: &'a [u8],
    /// The transfer header.
    header: TransferHeader16Bit,
}

impl<'a> TransferBlock16Bit<'a> {
    /// Read a transfer block a device sent, all of it.
    ///
    /// # Errors
    ///
    /// An [`TransferBlock16BitError`] naming the header or datagram pointer field that broke the rule.
    ///
    /// # Examples
    ///
    /// One frame of three bytes in a block the device sent:
    /// ```
    /// use universal_serial_bus_host::ethernet_device::transfer_block_16_bit::TransferBlock16Bit;
    ///
    /// let mut block = [0u8; 32];
    /// block[..12].copy_from_slice(&[
    ///     0x4e, 0x43, 0x4d, 0x48, 12, 0, 3, 0, 32, 0, 12, 0,
    /// ]);
    /// block[12..20].copy_from_slice(&[0x4e, 0x43, 0x4d, 0x30, 16, 0, 0, 0]);
    /// block[20..24].copy_from_slice(&[28, 0, 3, 0]);
    /// block[24..28].copy_from_slice(&[0, 0, 0, 0]);
    /// block[28..].copy_from_slice(&[0xaa, 0xbb, 0xcc, 0]);
    /// let transfer = TransferBlock16Bit::parse(&block).unwrap();
    /// assert_eq!(transfer.header().sequence(), 3);
    /// let datagrams: Vec<_> = transfer.datagrams().collect();
    /// assert_eq!(datagrams.len(), 1);
    /// assert_eq!(datagrams[0].bytes(), [0xaa, 0xbb, 0xcc]);
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn parse(block: &'a [u8]) -> Result<TransferBlock16Bit<'a>, TransferBlock16BitError> {
        let header = TransferHeader16Bit::parse(block)?;
        let block_length = usize::from(header.block_length_bytes);
        let length = if block_length == 0 {
            block.len()
        } else {
            block_length
        };
        if length < TRANSFER_HEADER_16_BIT_BYTES || length > block.len() {
            return Err(TransferBlock16BitError::LengthOutsideBlock {
                block_length_bytes: header.block_length_bytes,
                received_length_bytes: block.len(),
            });
        }
        let first = usize::from(header.datagram_pointer_offset_bytes);
        if first % DATAGRAM_POINTER_16_BIT_ENTRY_BYTES != 0
            || first < TRANSFER_HEADER_16_BIT_BYTES
            || first + DATAGRAM_POINTER_16_BIT_HEADER_BYTES > length
        {
            return Err(TransferBlock16BitError::DatagramPointerOutsideBlock {
                offset_bytes: header.datagram_pointer_offset_bytes,
                block_length_bytes: length,
            });
        }
        // One walk of the chain. Each pointer's length and its link to the next are checked before
        // its entries, and each entry is checked as it is read, so the zero entry that ends a
        // pointer must be its last.
        let mut pointer = Some(first);
        while let Some(at) = pointer {
            let end = datagram_pointer_end(block, length, at)?;
            let next = next_pointer(block, length, at, end)?;
            let mut entry = at + DATAGRAM_POINTER_16_BIT_HEADER_BYTES;
            loop {
                if entry + DATAGRAM_POINTER_16_BIT_ENTRY_BYTES > end {
                    return Err(TransferBlock16BitError::DatagramPointerNotTerminated {
                        offset_bytes: at as u16,
                    });
                }
                let index = u16::from_le_bytes([block[entry], block[entry + 1]]);
                let datagram_length = u16::from_le_bytes([block[entry + 2], block[entry + 3]]);
                entry += DATAGRAM_POINTER_16_BIT_ENTRY_BYTES;
                if index == 0 && datagram_length == 0 {
                    if entry != end {
                        return Err(TransferBlock16BitError::DatagramPointerNotTerminated {
                            offset_bytes: at as u16,
                        });
                    }
                    break;
                }
                datagram_inside(block, length, first, index, datagram_length)?;
            }
            pointer = next;
        }
        Ok(TransferBlock16Bit { block, header })
    }

    /// The block's transfer header.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn header(&self) -> TransferHeader16Bit {
        self.header
    }

    /// The frames in the block, in the order its datagram pointers list them.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub fn datagrams(&self) -> Datagrams<'a> {
        Datagrams {
            block: self.block,
            pointer: usize::from(self.header.datagram_pointer_offset_bytes),
            entry: usize::from(self.header.datagram_pointer_offset_bytes)
                + DATAGRAM_POINTER_16_BIT_HEADER_BYTES,
            end: usize::from(self.header.datagram_pointer_offset_bytes)
                + usize::from(u16::from_le_bytes([
                    self.block[usize::from(self.header.datagram_pointer_offset_bytes) + 4],
                    self.block[usize::from(self.header.datagram_pointer_offset_bytes) + 5],
                ])),
        }
    }
}

/// The next datagram pointer after the one at `pointer`, which ends at `end`, or `None` at the end
/// of the chain. The next one lies past `end`, so no two pointers share a byte and the chain
/// cannot loop.
fn next_pointer(
    block: &[u8],
    length: usize,
    pointer: usize,
    end: usize,
) -> Result<Option<usize>, TransferBlock16BitError> {
    let next = u16::from_le_bytes([block[pointer + 6], block[pointer + 7]]);
    if next == 0 {
        return Ok(None);
    }
    let at = usize::from(next);
    if at < end
        || at % DATAGRAM_POINTER_16_BIT_ENTRY_BYTES != 0
        || at + DATAGRAM_POINTER_16_BIT_HEADER_BYTES > length
    {
        return Err(TransferBlock16BitError::DatagramPointerChain {
            from_offset_bytes: pointer as u16,
            to_offset_bytes: next,
        });
    }
    Ok(Some(at))
}

/// Check that the datagram at `index` of `datagram_length` bytes lies after the transfer header,
/// inside the block's `length`, and clear of every datagram pointer in the chain from `first`.
/// Linux's `f_ncm` places its datagrams before their pointer, and the specification leaves the
/// placement to the device, so any other placement is accepted.
fn datagram_inside(
    block: &[u8],
    length: usize,
    first: usize,
    index: u16,
    datagram_length: u16,
) -> Result<(), TransferBlock16BitError> {
    if datagram_length == 0 {
        return Err(TransferBlock16BitError::EmptyDatagram {
            offset_bytes: index,
        });
    }
    let start = usize::from(index);
    if start < TRANSFER_HEADER_16_BIT_BYTES {
        return Err(TransferBlock16BitError::DatagramInHeader {
            offset_bytes: index,
        });
    }
    let end = start + usize::from(datagram_length);
    if end > length {
        return Err(TransferBlock16BitError::DatagramOutsideBlock {
            offset_bytes: index,
            length_bytes: datagram_length,
            block_length_bytes: length,
        });
    }
    clear_of_pointers(block, length, first, index, end)
}

/// Check that the datagram at `index`, which ends at `end`, shares no byte with any datagram
/// pointer in the chain from `first`. [`TransferBlock16Bit::parse`] reaches a datagram before it has
/// walked the pointers after the datagram's own, so this walk checks each pointer's length as it
/// goes, and a pointer whose length is broken ends the walk with the same refusal. Its own proof is
/// `verification::a_datagram_is_clear_of_every_pointer_in_the_chain`, which the reader's proof
/// relies on in place of this walk.
fn clear_of_pointers(
    block: &[u8],
    length: usize,
    first: usize,
    index: u16,
    end: usize,
) -> Result<(), TransferBlock16BitError> {
    let start = usize::from(index);
    let mut pointer = Some(first);
    while let Some(at) = pointer {
        let pointer_end = datagram_pointer_end(block, length, at)?;
        if start < pointer_end && at < end {
            return Err(TransferBlock16BitError::DatagramOverlapsPointer {
                offset_bytes: index,
                pointer_offset_bytes: at as u16,
            });
        }
        pointer = next_pointer(block, length, at, pointer_end)?;
    }
    Ok(())
}

/// The first byte after the datagram pointer at `pointer`, checked against `length`.
fn datagram_pointer_end(
    block: &[u8],
    length: usize,
    pointer: usize,
) -> Result<usize, TransferBlock16BitError> {
    let signature = u32::from_le_bytes([
        block[pointer],
        block[pointer + 1],
        block[pointer + 2],
        block[pointer + 3],
    ]);
    if signature != DATAGRAM_POINTER_16_BIT_NO_CYCLIC_REDUNDANCY_CHECK_SIGNATURE
        && signature != DATAGRAM_POINTER_16_BIT_CYCLIC_REDUNDANCY_CHECK_SIGNATURE
    {
        return Err(TransferBlock16BitError::NotADatagramPointer {
            offset_bytes: pointer as u16,
            signature,
        });
    }
    let pointer_length = u16::from_le_bytes([block[pointer + 4], block[pointer + 5]]);
    let pointer_length = usize::from(pointer_length);
    if pointer_length < DATAGRAM_POINTER_16_BIT_MINIMUM_BYTES
        || pointer_length % DATAGRAM_POINTER_16_BIT_ENTRY_BYTES != 0
    {
        return Err(TransferBlock16BitError::DatagramPointerLength {
            offset_bytes: pointer as u16,
            length_bytes: pointer_length as u16,
        });
    }
    let end = pointer.checked_add(pointer_length).ok_or(
        TransferBlock16BitError::DatagramPointerLength {
            offset_bytes: pointer as u16,
            length_bytes: pointer_length as u16,
        },
    )?;
    if end > length {
        return Err(TransferBlock16BitError::DatagramPointerLength {
            offset_bytes: pointer as u16,
            length_bytes: pointer_length as u16,
        });
    }
    Ok(end)
}

/// **The frames of a transfer block**, in the order its datagram pointers list them.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy)]
pub struct Datagrams<'a> {
    /// The block itself.
    block: &'a [u8],
    /// The datagram pointer being read.
    pointer: usize,
    /// The next entry of that pointer.
    entry: usize,
    /// The first byte after that pointer.
    end: usize,
}

impl<'a> Iterator for Datagrams<'a> {
    type Item = Datagram<'a>;

    fn next(&mut self) -> Option<Datagram<'a>> {
        loop {
            if self.entry + DATAGRAM_POINTER_16_BIT_ENTRY_BYTES > self.end {
                let next = u16::from_le_bytes([
                    *self.block.get(self.pointer + 6)?,
                    *self.block.get(self.pointer + 7)?,
                ]);
                if next == 0 {
                    return None;
                }
                // `TransferBlock16Bit::parse` refuses a next pointer at or before the end of the one
                // naming it, so a walk of a block it accepted always moves forward; a pointer
                // that stayed on the one it is leaving would read that pointer forever.
                debug_assert!(
                    usize::from(next) > self.pointer,
                    "the walk moves forward to each next pointer"
                );
                self.pointer = usize::from(next);
                self.entry = self.pointer + DATAGRAM_POINTER_16_BIT_HEADER_BYTES;
                let length = u16::from_le_bytes([
                    *self.block.get(self.pointer + 4)?,
                    *self.block.get(self.pointer + 5)?,
                ]);
                self.end = self.pointer + usize::from(length);
                continue;
            }
            let index = u16::from_le_bytes([
                *self.block.get(self.entry)?,
                *self.block.get(self.entry + 1)?,
            ]);
            let length = u16::from_le_bytes([
                *self.block.get(self.entry + 2)?,
                *self.block.get(self.entry + 3)?,
            ]);
            self.entry += DATAGRAM_POINTER_16_BIT_ENTRY_BYTES;
            if index == 0 && length == 0 {
                self.entry = self.end;
                continue;
            }
            let start = usize::from(index);
            let end = start.checked_add(usize::from(length))?;
            return Some(Datagram {
                offset_bytes: index,
                length_bytes: length,
                bytes: self.block.get(start..end)?,
            });
        }
    }
}

impl core::iter::FusedIterator for Datagrams<'_> {}

/// **Where a device asks the host to place what it sends** (NCM 1.0 section 6.2.1, the
/// `wNdpOut...` fields of the reply to `GET_NTB_PARAMETERS`): each frame starts at an offset whose
/// remainder by `divisor` is `remainder`, and the datagram pointer starts on a multiple of
/// `pointer_alignment`.
///
/// [`BlockLayout::FOUR_BYTES`] is the layout of a device that asks for the least, and the one a
/// caller that has not read the device's parameters can use; a device that asks for more refuses
/// a block laid out by less.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockLayout {
    /// `wNdpOutDivisor`.
    divisor: u16,
    /// `wNdpOutPayloadRemainder`.
    remainder: u16,
    /// `wNdpOutAlignment`.
    pointer_alignment: u16,
}

impl BlockLayout {
    /// Every frame and the pointer on a four-byte boundary: divisor 4, remainder 0, alignment 4.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub const FOUR_BYTES: BlockLayout = BlockLayout {
        divisor: 4,
        remainder: 0,
        pointer_alignment: 4,
    };

    /// The layout a device's transfer block parameters ask for.
    ///
    /// # Errors
    ///
    /// [`TransferBlock16BitBuildError::UnusableLayout`] for a divisor or pointer alignment that is not
    /// a power of two of at least 4, or a remainder not below the divisor. Linux's `cdc_ncm`
    /// replaces such a value with 4 or 0; this refuses it, so the caller sees what the device
    /// reported.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::ethernet_device::transfer_block_16_bit::BlockLayout;
    ///
    /// let layout = BlockLayout::new(16, 2, 8).unwrap();
    /// assert_eq!(
    ///     (
    ///         layout.divisor_bytes(),
    ///         layout.remainder_bytes(),
    ///         layout.pointer_alignment_bytes(),
    ///     ),
    ///     (16, 2, 8)
    /// );
    /// assert!(BlockLayout::new(6, 0, 4).is_err());
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub const fn new(
        divisor: u16,
        remainder: u16,
        pointer_alignment: u16,
    ) -> Result<BlockLayout, TransferBlock16BitBuildError> {
        if divisor < 4
            || !divisor.is_power_of_two()
            || remainder >= divisor
            || pointer_alignment < 4
            || !pointer_alignment.is_power_of_two()
        {
            return Err(TransferBlock16BitBuildError::UnusableLayout {
                divisor_bytes: divisor,
                remainder_bytes: remainder,
                pointer_alignment_bytes: pointer_alignment,
            });
        }
        Ok(BlockLayout {
            divisor,
            remainder,
            pointer_alignment,
        })
    }

    /// (`divisor`, `wNdpOutDivisor`): each frame's offset is `remainder` past a multiple of it.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "wNdpOutDivisor")]
    #[must_use]
    pub const fn divisor_bytes(&self) -> u16 {
        self.divisor
    }

    /// (`remainder`, `wNdpOutPayloadRemainder`): each frame's offset modulo the divisor.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "wNdpOutPayloadRemainder")]
    #[must_use]
    pub const fn remainder_bytes(&self) -> u16 {
        self.remainder
    }

    /// (`pointer_alignment`, `wNdpOutAlignment`): the datagram pointer's offset is a multiple of
    /// it.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "wNdpOutAlignment")]
    #[must_use]
    pub const fn pointer_alignment_bytes(&self) -> u16 {
        self.pointer_alignment
    }

    /// The first offset at or after `offset` where the pointer may start.
    const fn pointer_at(&self, offset: usize) -> usize {
        let alignment = self.pointer_alignment as usize;
        offset.next_multiple_of(alignment)
    }

    /// The first offset at or after `offset` where a frame may start.
    const fn frame_at(&self, offset: usize) -> usize {
        let divisor = self.divisor as usize;
        let remainder = self.remainder as usize;
        offset + (remainder + divisor - offset % divisor) % divisor
    }
}

/// **Build a 16-bit transfer block** from `datagrams` in `buffer`, with sequence number
/// `sequence`, laid out as `layout` asks, and answer how many bytes of the buffer it fills.
///
/// The block opens with the transfer header, then one datagram pointer at the first offset the
/// layout allows, then the frames, each at the first offset the layout allows after the one
/// before. The gaps are zero, and the block ends with the last frame. A caller sends the answer's
/// bytes.
///
/// # Errors
///
/// A [`TransferBlock16BitBuildError`] for no datagrams, a frame of no bytes or too many bytes, a block
/// that does not fit a 16-bit length, or a buffer too short for it.
///
/// # Examples
///
/// Two frames of three bytes each:
/// ```
/// use universal_serial_bus_host::ethernet_device::transfer_block_16_bit::{
///     BlockLayout, TransferBlock16Bit, build_transfer_block_16_bit,
/// };
///
/// let mut block = [0u8; 64];
/// let frames: [&[u8]; 2] = [&[1, 2, 3], &[4, 5, 6]];
/// let written = build_transfer_block_16_bit(&mut block, 9, &frames, BlockLayout::FOUR_BYTES).unwrap();
/// assert_eq!(written, 39);
/// let transfer = TransferBlock16Bit::parse(&block[..written]).unwrap();
/// assert_eq!(transfer.header().sequence(), 9);
/// let frames: Vec<&[u8]> = transfer.datagrams().map(|datagram| datagram.bytes()).collect();
/// assert_eq!(frames, [&[1, 2, 3][..], &[4, 5, 6][..]]);
/// ```
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "NTB16")]
pub fn build_transfer_block_16_bit(
    buffer: &mut [u8],
    sequence: u16,
    datagrams: &[&[u8]],
    layout: BlockLayout,
) -> Result<usize, TransferBlock16BitBuildError> {
    let count = datagrams.len();
    if count == 0 {
        return Err(TransferBlock16BitBuildError::NoDatagrams);
    }
    let pointer_length = count
        .checked_add(1)
        .and_then(|entries| entries.checked_mul(DATAGRAM_POINTER_16_BIT_ENTRY_BYTES))
        .and_then(|entries| entries.checked_add(DATAGRAM_POINTER_16_BIT_HEADER_BYTES))
        .ok_or(TransferBlock16BitBuildError::TooManyDatagrams { count })?;
    let pointer = layout.pointer_at(TRANSFER_HEADER_16_BIT_BYTES);
    let pointer_end = pointer
        .checked_add(pointer_length)
        .filter(|end| *end <= usize::from(u16::MAX))
        .ok_or(TransferBlock16BitBuildError::TooManyDatagrams { count })?;
    let mut block_length = pointer_end;
    for (index, datagram) in datagrams.iter().enumerate() {
        if datagram.is_empty() {
            return Err(TransferBlock16BitBuildError::EmptyDatagram { index });
        }
        if datagram.len() > usize::from(u16::MAX) {
            return Err(TransferBlock16BitBuildError::DatagramTooLong {
                length_bytes: datagram.len(),
            });
        }
        block_length = layout.frame_at(block_length) + datagram.len();
        if block_length > usize::from(u16::MAX) {
            return Err(TransferBlock16BitBuildError::BlockTooLong);
        }
    }
    if buffer.len() < block_length {
        return Err(TransferBlock16BitBuildError::BufferTooSmall {
            needed_bytes: block_length,
            buffer_length_bytes: buffer.len(),
        });
    }
    let buffer = &mut buffer[..block_length];
    buffer.fill(0);
    let header = TransferHeader16Bit::new(sequence, block_length as u16, pointer as u16);
    buffer[..TRANSFER_HEADER_16_BIT_BYTES].copy_from_slice(&header.to_le_bytes());
    buffer[pointer..pointer + 4].copy_from_slice(
        &DATAGRAM_POINTER_16_BIT_NO_CYCLIC_REDUNDANCY_CHECK_SIGNATURE.to_le_bytes(),
    );
    buffer[pointer + 4..pointer + 6].copy_from_slice(&(pointer_length as u16).to_le_bytes());
    let mut entry = pointer + DATAGRAM_POINTER_16_BIT_HEADER_BYTES;
    let mut data = pointer_end;
    for datagram in datagrams {
        data = layout.frame_at(data);
        buffer[entry..entry + 2].copy_from_slice(&(data as u16).to_le_bytes());
        buffer[entry + 2..entry + 4].copy_from_slice(&(datagram.len() as u16).to_le_bytes());
        buffer[data..data + datagram.len()].copy_from_slice(datagram);
        entry += DATAGRAM_POINTER_16_BIT_ENTRY_BYTES;
        data += datagram.len();
    }
    Ok(block_length)
}

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod verification {
    use super::*;

    /// Falsification: replayable `falsifications/ethernet_device.transfer_block_16_bit.verification.the_transfer_header_round_trips.patch`
    /// **The transfer header builder and parser round-trip, and the parser refuses every byte
    /// string shorter than one header**: for every sequence number, block length and pointer
    /// offset, the twelve bytes [`TransferHeader16Bit::to_le_bytes`] writes parse back to the same
    /// header.
    #[kani::proof]
    fn the_transfer_header_round_trips() {
        let sequence: u16 = kani::any();
        let block_length: u16 = kani::any();
        let pointer_offset: u16 = kani::any();
        let header = TransferHeader16Bit::new(sequence, block_length, pointer_offset);
        assert!(TransferHeader16Bit::parse(&header.to_le_bytes()) == Ok(header));
        let short: [u8; 11] = kani::any();
        assert!(
            TransferHeader16Bit::parse(&short)
                == Err(TransferBlock16BitError::WrongLength {
                    received_length_bytes: 11,
                    needed_bytes: 12
                })
        );
    }

    /// Falsification: replayable `falsifications/ethernet_device.transfer_block_16_bit.verification.the_block_reader_is_total_and_accepts_only_inside_the_block.patch`
    /// **The transfer block reader never panics, and every datagram it answers lies after the
    /// transfer header, inside the block's own length and clear of its datagram pointer**: for
    /// every 32-byte block, whose signatures and one pointer are fixed so that the solver reaches
    /// the datagram list, with that pointer at 12 or at 16 (after a datagram, as Linux's `f_ncm`
    /// lays a block out), and every prefix of one. The overlap walk is replaced by
    /// [`clear_of_pointers_as_proved`], which answers anything its own proof allows.
    #[kani::proof]
    #[kani::unwind(8)]
    #[kani::stub(clear_of_pointers, clear_of_pointers_as_proved)]
    fn the_block_reader_is_total_and_accepts_only_inside_the_block() {
        let mut block: [u8; 32] = kani::any();
        let pointer: usize = if kani::any() { 12 } else { 16 };
        block[0..4].copy_from_slice(&TRANSFER_HEADER_16_BIT_SIGNATURE.to_le_bytes());
        block[4..6].copy_from_slice(&(TRANSFER_HEADER_16_BIT_BYTES as u16).to_le_bytes());
        block[10..12].copy_from_slice(&(pointer as u16).to_le_bytes());
        block[pointer..pointer + 4].copy_from_slice(
            &DATAGRAM_POINTER_16_BIT_NO_CYCLIC_REDUNDANCY_CHECK_SIGNATURE.to_le_bytes(),
        );
        block[pointer + 4..pointer + 6]
            .copy_from_slice(&(DATAGRAM_POINTER_16_BIT_MINIMUM_BYTES as u16).to_le_bytes());
        block[pointer + 6..pointer + 8].fill(0);
        block[pointer + 12..pointer + 16].fill(0);
        let len: usize = kani::any();
        kani::assume(len <= block.len());
        block[8..10].copy_from_slice(&(len as u16).to_le_bytes());
        if let Ok(transfer) = TransferBlock16Bit::parse(&block[..len]) {
            let block_length = if transfer.header().block_length_bytes() == 0 {
                len
            } else {
                usize::from(transfer.header().block_length_bytes())
            };
            assert!(
                block_length <= len,
                "the block length is inside the transfer"
            );
            let mut count = 0usize;
            for datagram in transfer.datagrams() {
                let start = usize::from(datagram.offset_bytes());
                let end = start + usize::from(datagram.length_bytes());
                assert!(start >= TRANSFER_HEADER_16_BIT_BYTES, "after the header");
                assert!(
                    end <= pointer || start >= pointer + DATAGRAM_POINTER_16_BIT_MINIMUM_BYTES,
                    "clear of its pointer"
                );
                assert!(end <= block_length, "inside the block");
                assert!(datagram.bytes() == &block[start..end], "the bytes it names");
                count += 1;
                assert!(count <= 1, "at most the one entry");
            }
            kani::cover!(true, "a block is read");
            kani::cover!(pointer == 16 && count == 1, "a datagram before its pointer");
        }
    }

    /// **What [`clear_of_pointers`] is proved to answer, and nothing more**, for the reader's and
    /// the builder's proofs: a refusal for a datagram that shares a byte with the first pointer of
    /// the chain, acceptance of any other datagram when that pointer is the only one, and either
    /// answer when the chain goes on. Every answer the real walk gives is one of these, by
    /// [`a_datagram_is_clear_of_every_pointer_in_the_chain`], so the reader's proof holds of the
    /// real walk without unwinding it once per entry. Kani's function contracts
    /// (`kani::requires`, `kani::ensures`, `stub_verified`) would state this link in the code; the
    /// shared lint shim the clippy `--cfg kani` pass compiles against has none of them yet.
    #[allow(dead_code)] // Named only in `kani::stub`, which the lint shim does not read.
    fn clear_of_pointers_as_proved(
        block: &[u8],
        _length: usize,
        first: usize,
        index: u16,
        end: usize,
    ) -> Result<(), TransferBlock16BitError> {
        let first_end =
            first + usize::from(u16::from_le_bytes([block[first + 4], block[first + 5]]));
        let overlaps_first = usize::from(index) < first_end && first < end;
        let only = block[first + 6] == 0 && block[first + 7] == 0;
        if !overlaps_first && (only || kani::any()) {
            Ok(())
        } else {
            Err(TransferBlock16BitError::DatagramOverlapsPointer {
                offset_bytes: index,
                pointer_offset_bytes: first as u16,
            })
        }
    }

    /// Falsification: replayable `falsifications/ethernet_device.transfer_block_16_bit.verification.a_datagram_is_clear_of_every_pointer_in_the_chain.patch`
    /// **The overlap check accepts a datagram exactly when it shares no byte with any datagram
    /// pointer in the chain, and never panics**: for every 48-byte block whose chain from `first`
    /// the reader accepts (one pointer, or two, the most 48 bytes hold), and every
    /// datagram after the transfer header and inside the block.
    #[kani::proof]
    #[kani::unwind(4)]
    fn a_datagram_is_clear_of_every_pointer_in_the_chain() {
        let block: [u8; 48] = kani::any();
        let length: usize = kani::any();
        kani::assume(length <= block.len());
        let first: usize = kani::any();
        kani::assume(first <= length);
        kani::assume(
            first >= TRANSFER_HEADER_16_BIT_BYTES
                && first + DATAGRAM_POINTER_16_BIT_HEADER_BYTES <= length,
        );
        // The chain as the reader accepts it: each pointer named and inside `length`,
        // each next one past the end of the last.
        let mut chain = [(0usize, 0usize); 2];
        let mut links = 0;
        let mut pointer = Some(first);
        while let Some(at) = pointer {
            let end = datagram_pointer_end(&block, length, at);
            kani::assume(end.is_ok());
            let end = end.unwrap_or(0);
            chain[links] = (at, end);
            links += 1;
            let next = next_pointer(&block, length, at, end);
            kani::assume(next.is_ok());
            pointer = next.unwrap_or(None);
        }
        let index: u16 = kani::any();
        let datagram_length: u16 = kani::any();
        let start = usize::from(index);
        let end = start + usize::from(datagram_length);
        kani::assume(
            datagram_length != 0 && start >= TRANSFER_HEADER_16_BIT_BYTES && end <= length,
        );
        let overlaps = chain[..links]
            .iter()
            .any(|&(at, pointer_end)| start < pointer_end && at < end);
        let verdict = clear_of_pointers(&block, length, first, index, end);
        assert!(verdict.is_ok() == !overlaps, "accepted exactly when clear");
        if let Err(refusal) = verdict {
            assert!(
                matches!(refusal, TransferBlock16BitError::DatagramOverlapsPointer {
                    pointer_offset_bytes: pointer, ..
                } if chain[..links].iter().any(|&(at, _)| at == usize::from(pointer))),
                "the refusal names a pointer of the chain"
            );
        }
        kani::cover!(
            links == 2 && verdict.is_err(),
            "a two-pointer chain refuses"
        );
        kani::cover!(links == 2 && verdict.is_ok(), "a two-pointer chain accepts");
    }

    /// Falsification: replayable `falsifications/ethernet_device.transfer_block_16_bit.verification.the_block_builder_lays_out_a_block_the_reader_accepts.patch`
    /// **The layout refuses what NCM 1.0 does not allow, the builder never panics, and every block
    /// it builds parses back with the same sequence number and the frame it was given, where the
    /// layout asks**: for every divisor, remainder and pointer alignment, and for every sequence
    /// number and layout up to 16, a four-byte frame laid out in a 64-byte buffer. The overlap
    /// walk is replaced by [`clear_of_pointers_as_proved`], as in the reader's proof.
    #[kani::proof]
    #[kani::unwind(6)]
    #[kani::stub(clear_of_pointers, clear_of_pointers_as_proved)]
    fn the_block_builder_lays_out_a_block_the_reader_accepts() {
        let (divisor, remainder, pointer_alignment): (u16, u16, u16) =
            (kani::any(), kani::any(), kani::any());
        let allowed = divisor >= 4
            && divisor.is_power_of_two()
            && remainder < divisor
            && pointer_alignment >= 4
            && pointer_alignment.is_power_of_two();
        let Ok(layout) = BlockLayout::new(divisor, remainder, pointer_alignment) else {
            assert!(!allowed, "every layout NCM allows");
            return;
        };
        assert!(allowed, "only a layout NCM allows");
        kani::assume(divisor <= 16 && pointer_alignment <= 16);
        let content = [0x11, 0x22, 0x33, 0x44];
        let sequence: u16 = kani::any();
        let mut buffer = [0u8; 64];
        let written = build_transfer_block_16_bit(&mut buffer, sequence, &[&content], layout)
            .expect("64 bytes hold the header, pointer and frame");
        assert!(written <= buffer.len(), "inside the buffer");
        let transfer = TransferBlock16Bit::parse(&buffer[..written]).expect("the block reads back");
        assert!(
            transfer.header().sequence() == sequence,
            "the sequence number"
        );
        assert!(
            transfer.header().block_length_bytes() as usize == written,
            "the block length"
        );
        assert!(
            transfer.header().datagram_pointer_offset_bytes() % pointer_alignment == 0,
            "the pointer where the layout asks"
        );
        let mut datagrams = transfer.datagrams();
        let datagram = datagrams.next().expect("the one frame");
        assert!(datagram.bytes() == content, "the frame");
        assert!(
            datagram.offset_bytes() % divisor == remainder,
            "the frame where the layout asks"
        );
        assert!(datagrams.next().is_none(), "and no other");
        kani::cover!(true, "a block is built");
    }
}
