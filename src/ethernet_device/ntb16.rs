//! **The 16-bit transfer block of the network control model** (USB Communications Class Subclass
//! Specification for Network Control Model Devices 1.0, called NCM 1.0 below, section 3).
//!
//! NCM packs Ethernet frames into a transfer block. The block opens with a transfer header
//! ([`Ntb16Header`], NCM 1.0 section 3.2.1), which names the block's length and the offset of the
//! first datagram pointer. Each datagram pointer ([`Ntb16`] reads the chain of them) lists the
//! frames in the block: an offset and a length for each, then a zero pair (NCM 1.0 section 3.3.1).
//!
//! - [`Ntb16::parse`] reads a block a device sent and answers [`Datagram`]s over its frames.
//! - [`build_ntb16`] lays a block out for the host to send, from the frames the caller holds.
//!
//! The blocks are the transport; the frames inside them, their Ethernet headers and the
//! encapsulated commands of NCM 1.0 section 6 are the caller's. A datagram pointer may name a
//! cyclic redundancy check (CRC) on each frame, which the pointer's signature says.

/// How many bytes a 16-bit transfer header holds: the signature, its length, the sequence
/// number, the block length and the offset of the first datagram pointer (NCM 1.0 section 3.2.1).
pub const NTB16_HEADER_BYTES: usize = 12;
/// How many bytes a datagram pointer holds before its entries: a signature, its length and the
/// offset of the next pointer (NCM 1.0 section 3.3.1).
pub const NDP16_HEADER_BYTES: usize = 8;
/// How many bytes one datagram pointer entry holds: an offset and a length (NCM 1.0 section
/// 3.3.1).
pub const NDP16_ENTRY_BYTES: usize = 4;
/// The shortest datagram pointer: its header, one entry and the zero entry that ends it (NCM 1.0
/// section 3.3.1).
pub const NDP16_MINIMUM_BYTES: usize = 16;
/// The signature of a 16-bit transfer header, `NCMH` in little-endian order (NCM 1.0 section
/// 3.2.1).
pub const NTH16_SIGNATURE: u32 = 0x484d_434e;
/// The signature of a datagram pointer whose datagrams carry no CRC, `NCM0` (NCM 1.0 section
/// 3.3.1).
pub const NDP16_NO_CRC_SIGNATURE: u32 = 0x304d_434e;
/// The signature of a datagram pointer whose datagrams end in a CRC, `NCM1` (NCM 1.0 section
/// 3.3.1).
pub const NDP16_CRC_SIGNATURE: u32 = 0x314d_434e;

/// **Why bytes are not a 16-bit transfer block.** Each names the field that broke the rule.
///
/// A later release may add a refusal, or a field to one, so a `match` on it ends in a wildcard
/// arm and a pattern on a variant's fields ends in `..`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Ntb16Error {
    /// Fewer bytes than the structure holds.
    #[non_exhaustive]
    WrongLength {
        /// How many bytes there were.
        received_bytes: usize,
        /// How many the structure holds.
        required_bytes: usize,
    },
    /// A signature or header length the specification does not define.
    NotAnNtb16,
    /// `wBlockLength` below the header's length or above the transfer.
    #[non_exhaustive]
    LengthOutsideBlock {
        /// (`length`, `wBlockLength` in NCM 1.0 section 3.2.1): the block's length.
        #[doc(alias = "wBlockLength")]
        length: u16,
        /// How many bytes the block holds.
        block_bytes: usize,
    },
    /// `wNdpIndex` unaligned, before the end of the header, or past the block.
    #[non_exhaustive]
    DatagramPointerOutsideBlock {
        /// `wNdpIndex`.
        offset: u16,
        /// How many bytes the block holds.
        block_bytes: usize,
    },
    /// A datagram pointer whose signature is neither `NCM0` nor `NCM1`.
    #[non_exhaustive]
    NotADatagramPointer {
        /// The pointer's offset in the block.
        offset: u16,
        /// The signature read there.
        signature: u32,
    },
    /// A datagram pointer length below 16, unaligned, or past the block.
    #[non_exhaustive]
    DatagramPointerLength {
        /// The pointer's offset in the block.
        offset: u16,
        /// (`length`, `wLength` in NCM 1.0 section 3.3.1): the pointer's length.
        #[doc(alias = "wLength")]
        length: u16,
    },
    /// A datagram pointer with no zero entry to end its list.
    #[non_exhaustive]
    DatagramPointerNotTerminated {
        /// The pointer's offset in the block.
        offset: u16,
    },
    /// A datagram that starts inside the transfer header.
    #[non_exhaustive]
    DatagramInHeader {
        /// The datagram's offset.
        index: u16,
    },
    /// A datagram that shares a byte with a datagram pointer of the block, its own or another in
    /// the chain.
    #[non_exhaustive]
    DatagramOverlapsPointer {
        /// The datagram's offset.
        index: u16,
        /// The offset of the pointer it overlaps.
        pointer: u16,
    },
    /// A datagram of no bytes, other than the zero entry that ends the list.
    #[non_exhaustive]
    EmptyDatagram {
        /// The datagram's offset.
        index: u16,
    },
    /// A datagram that ends past the block's `wBlockLength`.
    #[non_exhaustive]
    DatagramOutsideBlock {
        /// The datagram's offset.
        index: u16,
        /// (`length`, `wDatagramLength` in NCM 1.0 section 3.3.1): the datagram's length.
        #[doc(alias = "wDatagramLength")]
        length: u16,
        /// How many bytes the block holds.
        block_bytes: usize,
    },
    /// A next-pointer offset that does not lie past the end of the pointer naming it.
    #[non_exhaustive]
    DatagramPointerChain {
        /// The pointer the chain came from.
        from: u16,
        /// The next pointer it names.
        to: u16,
    },
}

/// One line in lower case with no closing period, naming the field that broke the rule.
impl core::fmt::Display for Ntb16Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::WrongLength {
                received_bytes,
                required_bytes,
            } => write!(
                f,
                "a transfer block of {received_bytes} bytes, not {required_bytes}"
            ),
            Self::NotAnNtb16 => f.write_str("not a 16-bit NCM transfer block"),
            Self::LengthOutsideBlock {
                length,
                block_bytes,
            } => write!(
                f,
                "a block length of {length} bytes in a block of {block_bytes}"
            ),
            Self::DatagramPointerOutsideBlock {
                offset,
                block_bytes,
            } => write!(
                f,
                "a datagram pointer at {offset} in a block of {block_bytes} bytes"
            ),
            Self::NotADatagramPointer { offset, signature } => {
                write!(
                    f,
                    "signature {signature:#010x} at {offset} is no datagram pointer"
                )
            }
            Self::DatagramPointerLength { offset, length } => {
                write!(f, "a datagram pointer of {length} bytes at {offset}")
            }
            Self::DatagramPointerNotTerminated { offset } => {
                write!(f, "the datagram pointer at {offset} does not end")
            }
            Self::DatagramInHeader { index } => {
                write!(f, "a datagram at {index} inside the transfer header")
            }
            Self::DatagramOverlapsPointer { index, pointer } => write!(
                f,
                "a datagram at {index} over the datagram pointer at {pointer}"
            ),
            Self::EmptyDatagram { index } => {
                write!(f, "a datagram at {index} of no bytes")
            }
            Self::DatagramOutsideBlock {
                index,
                length,
                block_bytes,
            } => write!(
                f,
                "a datagram at {index} of {length} bytes in a block of {block_bytes}"
            ),
            Self::DatagramPointerChain { from, to } => {
                write!(f, "a datagram pointer at {to} after one at {from}")
            }
        }
    }
}

impl core::error::Error for Ntb16Error {}

/// **Why frames are not a transfer block.** Each names the value that did not fit.
///
/// A later release may add a refusal, so a `match` on it ends in a wildcard arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Ntb16BuildError {
    /// No datagrams: a block carries at least one frame.
    NoDatagrams,
    /// More datagrams than a 16-bit block can name.
    TooManyDatagrams {
        /// How many were asked for.
        count: usize,
    },
    /// A datagram of no bytes.
    #[non_exhaustive]
    EmptyDatagram {
        /// The datagram's place in the list.
        index: usize,
    },
    /// A datagram longer than a 16-bit offset can name.
    #[non_exhaustive]
    DatagramTooLong {
        /// The datagram's length in bytes.
        length_bytes: usize,
    },
    /// A block that does not fit a 16-bit length.
    BlockTooLong,
    /// A buffer too short for the block that the frames need.
    #[non_exhaustive]
    BufferTooSmall {
        /// How many bytes the block needs.
        required_bytes: usize,
        /// How many the buffer holds.
        buffer_bytes: usize,
    },
}

/// One line in lower case with no closing period, naming the value that did not fit.
impl core::fmt::Display for Ntb16BuildError {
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
                required_bytes,
                buffer_bytes,
            } => write!(
                f,
                "a block of {required_bytes} bytes in a buffer of {buffer_bytes}"
            ),
        }
    }
}

impl core::error::Error for Ntb16BuildError {}

/// **The transfer header of a 16-bit transfer block** (NCM 1.0 section 3.2.1). Only
/// [`Ntb16Header::new`] and [`Ntb16Header::parse`] build one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ntb16Header {
    /// `wSequence`: the block's sequence number.
    sequence: u16,
    /// (`block_length`, `wBlockLength` in NCM 1.0 section 3.2.1): the block's length on the wire,
    /// padding included, or 0 for a block that a short packet ends.
    #[doc(alias = "wBlockLength")]
    block_length: u16,
    /// `wNdpIndex`: the offset of the first datagram pointer.
    ndp_index: u16,
}

impl Ntb16Header {
    /// Build the header of a block of `block_length` bytes, with sequence number `sequence`,
    /// whose first datagram pointer is at `ndp_index`.
    #[must_use]
    pub const fn new(sequence: u16, block_length: u16, ndp_index: u16) -> Ntb16Header {
        Ntb16Header {
            sequence,
            block_length,
            ndp_index,
        }
    }

    /// Read the twelve bytes of a transfer header.
    ///
    /// # Errors
    ///
    /// [`Ntb16Error::WrongLength`] below twelve bytes, and [`Ntb16Error::NotAnNtb16`] for another
    /// signature or a header length other than 12.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::ethernet_device::ntb16::Ntb16Header;
    ///
    /// let header = Ntb16Header::parse(&[
    ///     0x4e, 0x43, 0x4d, 0x48, 12, 0, 7, 0, 44, 0, 12, 0,
    /// ]).unwrap();
    /// assert_eq!(
    ///     (header.sequence(), header.block_length(), header.ndp_index()),
    ///     (7, 44, 12)
    /// );
    /// ```
    pub fn parse(bytes: &[u8]) -> Result<Ntb16Header, Ntb16Error> {
        if bytes.len() < NTB16_HEADER_BYTES {
            return Err(Ntb16Error::WrongLength {
                received_bytes: bytes.len(),
                required_bytes: NTB16_HEADER_BYTES,
            });
        }
        let signature = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        let header_length = u16::from_le_bytes([bytes[4], bytes[5]]);
        if signature != NTH16_SIGNATURE || header_length != NTB16_HEADER_BYTES as u16 {
            return Err(Ntb16Error::NotAnNtb16);
        }
        Ok(Ntb16Header {
            sequence: u16::from_le_bytes([bytes[6], bytes[7]]),
            block_length: u16::from_le_bytes([bytes[8], bytes[9]]),
            ndp_index: u16::from_le_bytes([bytes[10], bytes[11]]),
        })
    }

    /// `wSequence`: the block's sequence number.
    #[must_use]
    pub const fn sequence(&self) -> u16 {
        self.sequence
    }

    /// `wBlockLength`: the block's length on the wire, padding included, or 0 for a block that a
    /// short packet ends.
    #[must_use]
    pub const fn block_length(&self) -> u16 {
        self.block_length
    }

    /// `wNdpIndex`: the offset of the first datagram pointer.
    #[must_use]
    pub const fn ndp_index(&self) -> u16 {
        self.ndp_index
    }

    /// The twelve bytes of a transfer header.
    #[must_use]
    pub const fn to_le_bytes(&self) -> [u8; NTB16_HEADER_BYTES] {
        let [signature_0, signature_1, signature_2, signature_3] = NTH16_SIGNATURE.to_le_bytes();
        let [header_0, header_1] = (NTB16_HEADER_BYTES as u16).to_le_bytes();
        let [sequence_0, sequence_1] = self.sequence.to_le_bytes();
        let [block_0, block_1] = self.block_length.to_le_bytes();
        let [index_0, index_1] = self.ndp_index.to_le_bytes();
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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Datagram<'a> {
    /// The datagram's offset in its block.
    offset: u16,
    /// (`length`, `wDatagramLength` in NCM 1.0 section 3.3.1): the datagram's length.
    #[doc(alias = "wDatagramLength")]
    length: u16,
    /// The datagram itself.
    bytes: &'a [u8],
}

impl<'a> Datagram<'a> {
    /// The datagram's offset in its block, as the datagram pointer names it.
    #[must_use]
    pub const fn offset(&self) -> u16 {
        self.offset
    }

    /// The datagram's length in bytes.
    #[must_use]
    pub const fn length(&self) -> u16 {
        self.length
    }

    /// The datagram's bytes.
    #[must_use]
    pub const fn bytes(&self) -> &'a [u8] {
        self.bytes
    }
}

/// **A 16-bit transfer block read from a device** (NCM 1.0 section 3). Only [`Ntb16::parse`]
/// builds one, so every datagram it answers lies inside the block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ntb16<'a> {
    /// The block itself.
    block: &'a [u8],
    /// The transfer header.
    header: Ntb16Header,
}

impl<'a> Ntb16<'a> {
    /// Read a transfer block a device sent, all of it.
    ///
    /// # Errors
    ///
    /// An [`Ntb16Error`] naming the header or datagram pointer field that broke the rule.
    ///
    /// # Examples
    ///
    /// One frame of three bytes in a block the device sent:
    /// ```
    /// use universal_serial_bus_host::ethernet_device::ntb16::Ntb16;
    ///
    /// let mut block = [0u8; 32];
    /// block[..12].copy_from_slice(&[
    ///     0x4e, 0x43, 0x4d, 0x48, 12, 0, 3, 0, 32, 0, 12, 0,
    /// ]);
    /// block[12..20].copy_from_slice(&[0x4e, 0x43, 0x4d, 0x30, 16, 0, 0, 0]);
    /// block[20..24].copy_from_slice(&[28, 0, 3, 0]);
    /// block[24..28].copy_from_slice(&[0, 0, 0, 0]);
    /// block[28..].copy_from_slice(&[0xaa, 0xbb, 0xcc, 0]);
    /// let transfer = Ntb16::parse(&block).unwrap();
    /// assert_eq!(transfer.header().sequence(), 3);
    /// let datagrams: Vec<_> = transfer.datagrams().collect();
    /// assert_eq!(datagrams.len(), 1);
    /// assert_eq!(datagrams[0].bytes(), [0xaa, 0xbb, 0xcc]);
    /// ```
    pub fn parse(block: &'a [u8]) -> Result<Ntb16<'a>, Ntb16Error> {
        let header = Ntb16Header::parse(block)?;
        let block_length = usize::from(header.block_length);
        let length = if block_length == 0 {
            block.len()
        } else {
            block_length
        };
        if length < NTB16_HEADER_BYTES || length > block.len() {
            return Err(Ntb16Error::LengthOutsideBlock {
                length: header.block_length,
                block_bytes: block.len(),
            });
        }
        let first = usize::from(header.ndp_index);
        if first % NDP16_ENTRY_BYTES != 0
            || first < NTB16_HEADER_BYTES
            || first + NDP16_HEADER_BYTES > length
        {
            return Err(Ntb16Error::DatagramPointerOutsideBlock {
                offset: header.ndp_index,
                block_bytes: length,
            });
        }
        // The pointers first, so that each datagram can then be held clear of all of them.
        let mut pointer = Some(first);
        while let Some(at) = pointer {
            let end = datagram_pointer_end(block, length, at)?;
            terminator(block, at, end)?;
            pointer = next_pointer(block, length, at, end)?;
        }
        let mut pointer = Some(first);
        while let Some(at) = pointer {
            let end = datagram_pointer_end(block, length, at)?;
            let mut entry = at + NDP16_HEADER_BYTES;
            loop {
                let index = u16::from_le_bytes([block[entry], block[entry + 1]]);
                let datagram_length = u16::from_le_bytes([block[entry + 2], block[entry + 3]]);
                entry += NDP16_ENTRY_BYTES;
                if index == 0 && datagram_length == 0 {
                    break;
                }
                datagram_inside(block, length, first, index, datagram_length)?;
            }
            pointer = next_pointer(block, length, at, end)?;
        }
        Ok(Ntb16 { block, header })
    }

    /// The block's transfer header.
    #[must_use]
    pub const fn header(&self) -> Ntb16Header {
        self.header
    }

    /// The frames in the block, in the order its datagram pointers list them.
    #[must_use]
    pub fn datagrams(&self) -> Datagrams<'a> {
        Datagrams {
            block: self.block,
            pointer: usize::from(self.header.ndp_index),
            entry: usize::from(self.header.ndp_index) + NDP16_HEADER_BYTES,
            end: usize::from(self.header.ndp_index)
                + usize::from(u16::from_le_bytes([
                    self.block[usize::from(self.header.ndp_index) + 4],
                    self.block[usize::from(self.header.ndp_index) + 5],
                ])),
        }
    }
}

/// Check that the datagram pointer at `pointer`, which ends at `end`, lists its zero entry last
/// and nowhere before.
fn terminator(block: &[u8], pointer: usize, end: usize) -> Result<(), Ntb16Error> {
    let mut entry = pointer + NDP16_HEADER_BYTES;
    while entry + NDP16_ENTRY_BYTES <= end {
        if block[entry..entry + NDP16_ENTRY_BYTES] == [0; NDP16_ENTRY_BYTES] {
            if entry + NDP16_ENTRY_BYTES == end {
                return Ok(());
            }
            break;
        }
        entry += NDP16_ENTRY_BYTES;
    }
    Err(Ntb16Error::DatagramPointerNotTerminated {
        offset: pointer as u16,
    })
}

/// The next datagram pointer after the one at `pointer`, which ends at `end`, or `None` at the end
/// of the chain. The next one lies past `end`, so no two pointers share a byte and the chain
/// cannot loop.
fn next_pointer(
    block: &[u8],
    length: usize,
    pointer: usize,
    end: usize,
) -> Result<Option<usize>, Ntb16Error> {
    let next = u16::from_le_bytes([block[pointer + 6], block[pointer + 7]]);
    if next == 0 {
        return Ok(None);
    }
    let at = usize::from(next);
    if at < end || at % NDP16_ENTRY_BYTES != 0 || at + NDP16_HEADER_BYTES > length {
        return Err(Ntb16Error::DatagramPointerChain {
            from: pointer as u16,
            to: next,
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
) -> Result<(), Ntb16Error> {
    if datagram_length == 0 {
        return Err(Ntb16Error::EmptyDatagram { index });
    }
    let start = usize::from(index);
    if start < NTB16_HEADER_BYTES {
        return Err(Ntb16Error::DatagramInHeader { index });
    }
    let end = start + usize::from(datagram_length);
    if end > length {
        return Err(Ntb16Error::DatagramOutsideBlock {
            index,
            length: datagram_length,
            block_bytes: length,
        });
    }
    let mut pointer = Some(first);
    while let Some(at) = pointer {
        let pointer_end = at + usize::from(u16::from_le_bytes([block[at + 4], block[at + 5]]));
        if start < pointer_end && at < end {
            return Err(Ntb16Error::DatagramOverlapsPointer {
                index,
                pointer: at as u16,
            });
        }
        pointer = next_pointer(block, length, at, pointer_end)?;
    }
    Ok(())
}

/// The first byte after the datagram pointer at `pointer`, checked against `length`.
fn datagram_pointer_end(block: &[u8], length: usize, pointer: usize) -> Result<usize, Ntb16Error> {
    let signature = u32::from_le_bytes([
        block[pointer],
        block[pointer + 1],
        block[pointer + 2],
        block[pointer + 3],
    ]);
    if signature != NDP16_NO_CRC_SIGNATURE && signature != NDP16_CRC_SIGNATURE {
        return Err(Ntb16Error::NotADatagramPointer {
            offset: pointer as u16,
            signature,
        });
    }
    let pointer_length = u16::from_le_bytes([block[pointer + 4], block[pointer + 5]]);
    let pointer_length = usize::from(pointer_length);
    if pointer_length < NDP16_MINIMUM_BYTES || pointer_length % NDP16_ENTRY_BYTES != 0 {
        return Err(Ntb16Error::DatagramPointerLength {
            offset: pointer as u16,
            length: pointer_length as u16,
        });
    }
    let end = pointer
        .checked_add(pointer_length)
        .ok_or(Ntb16Error::DatagramPointerLength {
            offset: pointer as u16,
            length: pointer_length as u16,
        })?;
    if end > length {
        return Err(Ntb16Error::DatagramPointerLength {
            offset: pointer as u16,
            length: pointer_length as u16,
        });
    }
    Ok(end)
}

/// **The frames of a transfer block**, in the order its datagram pointers list them.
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
            if self.entry + NDP16_ENTRY_BYTES > self.end {
                let next = u16::from_le_bytes([
                    *self.block.get(self.pointer + 6)?,
                    *self.block.get(self.pointer + 7)?,
                ]);
                if next == 0 {
                    return None;
                }
                self.pointer = usize::from(next);
                self.entry = self.pointer + NDP16_HEADER_BYTES;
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
            self.entry += NDP16_ENTRY_BYTES;
            if index == 0 && length == 0 {
                self.entry = self.end;
                continue;
            }
            let start = usize::from(index);
            let end = start.checked_add(usize::from(length))?;
            return Some(Datagram {
                offset: index,
                length,
                bytes: self.block.get(start..end)?,
            });
        }
    }
}

impl core::iter::FusedIterator for Datagrams<'_> {}

/// **Build a 16-bit transfer block** from `datagrams` in `buffer`, with sequence number
/// `sequence`, and answer how many bytes of the buffer it fills.
///
/// The block opens with the transfer header, then one datagram pointer, then the frames, each
/// starting on a four-byte boundary and padded to one. A caller sends the answer's bytes.
///
/// # Errors
///
/// An [`Ntb16BuildError`] for no datagrams, a frame of no bytes or too many bytes, a block that
/// does not fit a 16-bit length, or a buffer too short for it.
///
/// # Examples
///
/// Two frames of three bytes each:
/// ```
/// use universal_serial_bus_host::ethernet_device::ntb16::{Ntb16, build_ntb16};
///
/// let mut block = [0u8; 64];
/// let written = build_ntb16(&mut block, 9, &[&[1, 2, 3], &[4, 5, 6]]).unwrap();
/// assert_eq!(written, 40);
/// let transfer = Ntb16::parse(&block[..written]).unwrap();
/// assert_eq!(transfer.header().sequence(), 9);
/// let frames: Vec<&[u8]> = transfer.datagrams().map(|datagram| datagram.bytes()).collect();
/// assert_eq!(frames, [&[1, 2, 3][..], &[4, 5, 6][..]]);
/// ```
pub fn build_ntb16(
    buffer: &mut [u8],
    sequence: u16,
    datagrams: &[&[u8]],
) -> Result<usize, Ntb16BuildError> {
    let count = datagrams.len();
    if count == 0 {
        return Err(Ntb16BuildError::NoDatagrams);
    }
    let pointer_length = NDP16_HEADER_BYTES
        .checked_add(
            count
                .checked_mul(NDP16_ENTRY_BYTES)
                .ok_or(Ntb16BuildError::TooManyDatagrams { count })?,
        )
        .and_then(|length| length.checked_add(NDP16_ENTRY_BYTES))
        .ok_or(Ntb16BuildError::TooManyDatagrams { count })?;
    let data_start = NTB16_HEADER_BYTES + pointer_length;
    if data_start > usize::from(u16::MAX) {
        return Err(Ntb16BuildError::TooManyDatagrams { count });
    }
    let mut block_length = data_start;
    for (index, datagram) in datagrams.iter().enumerate() {
        if datagram.is_empty() {
            return Err(Ntb16BuildError::EmptyDatagram { index });
        }
        if datagram.len() > usize::from(u16::MAX) {
            return Err(Ntb16BuildError::DatagramTooLong {
                length_bytes: datagram.len(),
            });
        }
        let padding = (NDP16_ENTRY_BYTES - datagram.len() % NDP16_ENTRY_BYTES) % NDP16_ENTRY_BYTES;
        block_length = block_length
            .checked_add(datagram.len() + padding)
            .ok_or(Ntb16BuildError::BlockTooLong)?;
        if block_length > usize::from(u16::MAX) {
            return Err(Ntb16BuildError::BlockTooLong);
        }
    }
    if buffer.len() < block_length {
        return Err(Ntb16BuildError::BufferTooSmall {
            required_bytes: block_length,
            buffer_bytes: buffer.len(),
        });
    }
    let header = Ntb16Header::new(sequence, block_length as u16, NTB16_HEADER_BYTES as u16);
    buffer[..NTB16_HEADER_BYTES].copy_from_slice(&header.to_le_bytes());
    buffer[NTB16_HEADER_BYTES..NTB16_HEADER_BYTES + NDP16_ENTRY_BYTES]
        .copy_from_slice(&NDP16_NO_CRC_SIGNATURE.to_le_bytes());
    buffer[NTB16_HEADER_BYTES + 4..NTB16_HEADER_BYTES + 6]
        .copy_from_slice(&(pointer_length as u16).to_le_bytes());
    buffer[NTB16_HEADER_BYTES + 6..NTB16_HEADER_BYTES + 8].fill(0);
    let mut entry = NTB16_HEADER_BYTES + NDP16_HEADER_BYTES;
    let mut data = data_start;
    for datagram in datagrams {
        buffer[entry..entry + 2].copy_from_slice(&(data as u16).to_le_bytes());
        buffer[entry + 2..entry + 4].copy_from_slice(&(datagram.len() as u16).to_le_bytes());
        buffer[data..data + datagram.len()].copy_from_slice(datagram);
        let padding = (NDP16_ENTRY_BYTES - datagram.len() % NDP16_ENTRY_BYTES) % NDP16_ENTRY_BYTES;
        buffer[data + datagram.len()..data + datagram.len() + padding].fill(0);
        entry += NDP16_ENTRY_BYTES;
        data += datagram.len() + padding;
    }
    buffer[entry..entry + NDP16_ENTRY_BYTES].fill(0);
    Ok(block_length)
}

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod verification {
    use super::*;

    /// Falsification: replayable `falsifications/ethernet_device.ntb16.verification.the_ntb16_header_round_trips.patch`
    /// **The transfer header builder and parser round-trip, and the parser refuses every byte
    /// string shorter than one header**: for every sequence number, block length and pointer
    /// offset, the twelve bytes [`Ntb16Header::to_le_bytes`] writes parse back to the same header.
    #[kani::proof]
    fn the_ntb16_header_round_trips() {
        let sequence: u16 = kani::any();
        let block_length: u16 = kani::any();
        let ndp_index: u16 = kani::any();
        let header = Ntb16Header::new(sequence, block_length, ndp_index);
        assert!(Ntb16Header::parse(&header.to_le_bytes()) == Ok(header));
        let short: [u8; 11] = kani::any();
        assert!(
            Ntb16Header::parse(&short)
                == Err(Ntb16Error::WrongLength {
                    received_bytes: 11,
                    required_bytes: 12
                })
        );
    }

    /// Falsification: replayable `falsifications/ethernet_device.ntb16.verification.the_ntb16_reader_is_total_and_accepts_only_inside_the_block.patch`
    /// **The transfer block reader never panics, and every datagram it answers lies after the
    /// transfer header, inside the block's own length and clear of its datagram pointer**: for
    /// every 32-byte block, whose signatures and one pointer are fixed so that the solver reaches
    /// the datagram list, with that pointer at 12 or at 16 (after a datagram, as Linux's `f_ncm`
    /// lays a block out), and every prefix of one.
    #[kani::proof]
    #[kani::unwind(8)]
    fn the_ntb16_reader_is_total_and_accepts_only_inside_the_block() {
        let mut block: [u8; 32] = kani::any();
        let pointer: usize = if kani::any() { 12 } else { 16 };
        block[0..4].copy_from_slice(&NTH16_SIGNATURE.to_le_bytes());
        block[4..6].copy_from_slice(&(NTB16_HEADER_BYTES as u16).to_le_bytes());
        block[10..12].copy_from_slice(&(pointer as u16).to_le_bytes());
        block[pointer..pointer + 4].copy_from_slice(&NDP16_NO_CRC_SIGNATURE.to_le_bytes());
        block[pointer + 4..pointer + 6]
            .copy_from_slice(&(NDP16_MINIMUM_BYTES as u16).to_le_bytes());
        block[pointer + 6..pointer + 8].fill(0);
        block[pointer + 12..pointer + 16].fill(0);
        let len: usize = kani::any();
        kani::assume(len <= block.len());
        block[8..10].copy_from_slice(&(len as u16).to_le_bytes());
        if let Ok(transfer) = Ntb16::parse(&block[..len]) {
            let block_length = if transfer.header().block_length() == 0 {
                len
            } else {
                usize::from(transfer.header().block_length())
            };
            assert!(
                block_length <= len,
                "the block length is inside the transfer"
            );
            let mut count = 0usize;
            for datagram in transfer.datagrams() {
                let start = usize::from(datagram.offset());
                let end = start + usize::from(datagram.length());
                assert!(start >= NTB16_HEADER_BYTES, "after the header");
                assert!(
                    end <= pointer || start >= pointer + NDP16_MINIMUM_BYTES,
                    "clear of its pointer"
                );
                assert!(end <= block_length, "inside the block");
                assert!(datagram.bytes() == &block[start..end], "the bytes it names");
                count += 1;
                assert!(count <= 1, "at most the one entry");
            }
            kani::cover!(true, "a block is read");
            kani::cover!(
                pointer == 16 && transfer.datagrams().count() == 1,
                "a datagram before its pointer"
            );
        }
    }

    /// Falsification: replayable `falsifications/ethernet_device.ntb16.verification.the_ntb16_builder_lays_out_a_block_the_reader_accepts.patch`
    /// **The builder never panics, and every block it builds parses back with the same sequence
    /// number and the frame it was given**: for every sequence number, a four-byte frame laid out
    /// in a 48-byte buffer.
    #[kani::proof]
    #[kani::unwind(6)]
    fn the_ntb16_builder_lays_out_a_block_the_reader_accepts() {
        let content = [0x11, 0x22, 0x33, 0x44];
        let sequence: u16 = kani::any();
        let mut buffer = [0u8; 48];
        let written = build_ntb16(&mut buffer, sequence, &[&content])
            .expect("48 bytes hold the header, pointer and frame");
        assert!(written <= buffer.len(), "inside the buffer");
        let transfer = Ntb16::parse(&buffer[..written]).expect("the block reads back");
        assert!(
            transfer.header().sequence() == sequence,
            "the sequence number"
        );
        assert!(
            transfer.header().block_length() as usize == written,
            "the block length"
        );
        let mut datagrams = transfer.datagrams();
        let datagram = datagrams.next().expect("the one frame");
        assert!(datagram.bytes() == content, "the frame");
        assert!(datagrams.next().is_none(), "and no other");
        kani::cover!(true, "a block is built");
    }
}
