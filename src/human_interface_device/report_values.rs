//! **Report layouts and the values in a report** (HID 1.11 section 8): where each field of a
//! report starts, and how to read its values from the report a device sent. [`report_fields`]
//! lays out one report of one kind at a time, and [`ReportFieldPosition::values`] reads a field's
//! values signed or unsigned by its logical minimum, refusing a report too short for it. The
//! parent module, [`human_interface_device`](super), parses the descriptor these read.

use super::{FieldKind, MainItem, MainItems, ReportDescriptorError, ReportField, main_items};

/// **Where one field sits in its report**, as [`report_fields`] gives it: the field and the bit
/// its first value starts at. Only [`report_fields`] builds one, and its fields are private, each
/// read through a method of the same name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct ReportFieldPosition<'a> {
    /// The field at that place.
    pub(super) field: ReportField<'a>,
    /// The first bit of the field's first value, from the first bit after the report ID byte when
    /// the report has one, else from the report's first bit.
    pub(super) bit_offset: u64,
}

impl<'a> ReportFieldPosition<'a> {
    /// The field at that place.
    #[must_use]
    pub const fn field(&self) -> ReportField<'a> {
        self.field
    }

    /// The first bit of the field's first value, from the first bit after the report ID byte when
    /// the report has one, else from the report's first bit. A field of `report_count` values of
    /// `report_size_bits` bits each takes the bits after it here one value at a time, so value
    /// `i` starts at `bit_offset() + i * report_size_bits`.
    #[must_use]
    pub const fn bit_offset(&self) -> u64 {
        self.bit_offset
    }

    /// **Read the field's values from a report.** `report` is the report as the device sent it,
    /// its report ID byte first when [`ReportField::report_id`] is `Some`. Each value is read
    /// signed when [`ReportField::logical_minimum`] is negative and unsigned otherwise (HID 1.11
    /// sections 5.8 and 6.2.2.7), least significant bit first, across byte boundaries. A field
    /// whose `report_size_bits` is zero reads as zero.
    ///
    /// The iterator counts exactly [`ReportField::report_count`] values and reads each one only
    /// when it is asked for, so a field of a million values costs nothing until they are read.
    ///
    /// # Errors
    ///
    /// [`ReportValueError::WrongReportId`] when the field belongs to a report and `report` starts
    /// with another ID or is empty; [`ReportValueError::ReportTooShort`] when the bytes after the
    /// ID do not hold every bit of every value; [`ReportValueError::ValueTooWide`] when a value
    /// takes more than 32 bits, the width this crate reads.
    ///
    /// # Examples
    ///
    /// The motion field of QEMU's `usb-mouse` report descriptor, read from a report the device
    /// sent: five to the right, three up, and no wheel turn.
    /// ```
    /// use universal_serial_bus_host::human_interface_device::{FieldKind, report_fields};
    ///
    /// # fn main() -> Result<(), Box<dyn core::error::Error>> {
    /// let report_descriptor = [
    ///     0x05, 0x01, 0x09, 0x02, 0xa1, 0x01, 0x09, 0x01, 0xa1, 0x00, //
    ///     0x05, 0x09, 0x19, 0x01, 0x29, 0x05, 0x15, 0x00, 0x25, 0x01, //
    ///     0x95, 0x05, 0x75, 0x01, 0x81, 0x02, 0x95, 0x01, 0x75, 0x03, 0x81, 0x01, //
    ///     0x05, 0x01, 0x09, 0x30, 0x09, 0x31, 0x09, 0x38, //
    ///     0x15, 0x81, 0x25, 0x7f, 0x75, 0x08, 0x95, 0x03, 0x81, 0x06, //
    /// ];
    /// let motion = report_fields(&report_descriptor, FieldKind::Input, None)
    ///     .filter_map(Result::ok)
    ///     .nth(2)
    ///     .expect("the third input field");
    /// assert_eq!(motion.bit_offset(), 8);
    /// let motion_values = motion.values(&[0x00, 0x05, 0xfd, 0x00])?;
    /// assert_eq!(motion_values.len(), 3);
    /// let values: Vec<i64> = motion_values.take(3).collect();
    /// assert_eq!(values, [5, -3, 0]);
    /// # Ok(())
    /// # }
    /// ```
    pub fn values<'r>(&self, report: &'r [u8]) -> Result<ReportValues<'r>, ReportValueError> {
        let payload = match self.field.report_id {
            Some(expected) => match report.split_first() {
                Some((&received, payload)) if received == expected => payload,
                Some((&received, _)) => {
                    return Err(ReportValueError::WrongReportId {
                        expected,
                        received: Some(received),
                    });
                }
                None => {
                    return Err(ReportValueError::WrongReportId {
                        expected,
                        received: None,
                    });
                }
            },
            None => report,
        };
        if self.field.report_size_bits > MAXIMUM_VALUE_BITS {
            return Err(ReportValueError::ValueTooWide {
                report_size_bits: self.field.report_size_bits,
            });
        }
        let field_bits =
            u64::from(self.field.report_size_bits) * u64::from(self.field.report_count);
        let needed_bits = self.bit_offset.saturating_add(field_bits);
        let payload_bits = (payload.len() as u64).saturating_mul(8);
        if needed_bits > payload_bits {
            let needed_payload_bytes = needed_bits.saturating_add(7) / 8;
            let report_id_bytes = u64::from(self.field.report_id.is_some());
            let needed_bytes =
                usize::try_from(needed_payload_bytes.saturating_add(report_id_bytes))
                    .unwrap_or(usize::MAX);
            return Err(ReportValueError::ReportTooShort {
                received_bytes: report.len(),
                needed_bytes,
            });
        }
        Ok(ReportValues {
            payload,
            bit_offset: self.bit_offset,
            report_size_bits: self.field.report_size_bits,
            report_count: self.field.report_count,
            next: 0,
            signed: self.field.logical_minimum < 0,
        })
    }
}

/// **The values of one field, one at a time**, as [`ReportFieldPosition::values`] reads them.
/// They count exactly [`ReportField::report_count`] and are read only as the iterator advances.
#[derive(Debug, Clone)]
pub struct ReportValues<'a> {
    /// The report's bytes after its ID, which the layout was checked against.
    payload: &'a [u8],
    /// The first bit of the first value.
    bit_offset: u64,
    /// How many bits one value takes.
    report_size_bits: u32,
    /// How many values there are.
    report_count: u32,
    /// How many have been read.
    next: u32,
    /// Whether a value is signed, from the field's logical minimum.
    signed: bool,
}

impl Iterator for ReportValues<'_> {
    type Item = i64;

    fn next(&mut self) -> Option<i64> {
        if self.next == self.report_count {
            return None;
        }
        let bit_offset = self.bit_offset + u64::from(self.next) * u64::from(self.report_size_bits);
        self.next += 1;
        Some(read_value(
            self.payload,
            bit_offset,
            self.report_size_bits,
            self.signed,
        ))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let left = usize::try_from(self.report_count - self.next).unwrap_or(usize::MAX);
        (left, Some(left))
    }
}

impl ExactSizeIterator for ReportValues<'_> {}

impl core::iter::FusedIterator for ReportValues<'_> {}

/// The widest value this crate reads: OpenBSD's `hid_get_data_sub` clamps a field to it
/// (`sys/dev/hid/hid.c` at `openbsd/src@67bfa48e18f3f4f81c6fac4fde6b56b5a5ffc2c1`).
pub const MAXIMUM_VALUE_BITS: u32 = 32;

/// The value at `bit_offset` of `payload`, `size` bits wide, signed or unsigned. The caller has
/// checked that the bytes it reads are in the payload and that `size` is at most
/// [`MAXIMUM_VALUE_BITS`], so every index here is in bounds.
fn read_value(payload: &[u8], bit_offset: u64, size: u32, signed: bool) -> i64 {
    if size == 0 {
        return 0;
    }
    let first_byte = (bit_offset / 8) as usize;
    let shift = (bit_offset % 8) as u32;
    // At most five bytes: seven bits of shift plus the widest value plus seven to round up.
    let bytes = (shift + size).div_ceil(8) as usize;
    let mut packed = 0_u64;
    for index in 0..bytes {
        packed |= u64::from(payload[first_byte + index]) << (8 * index as u32);
    }
    let mask = (1_u64 << size) - 1;
    let value = (packed >> shift) & mask;
    if signed && value & (1_u64 << (size - 1)) != 0 {
        (value | !mask) as i64
    } else {
        value as i64
    }
}

/// **One report's fields, in the order they are packed**, as [`report_fields`] reads them.
/// After a refusal it yields nothing more.
#[derive(Debug, Clone)]
pub struct ReportFields<'a> {
    pub(super) items: MainItems<'a>,
    pub(super) kind: FieldKind,
    pub(super) report_id: Option<u8>,
    pub(super) bit_offset: u64,
    pub(super) finished: bool,
}

/// **Compute where each field of one report starts** (HID 1.11 section 8): the fields of `kind`
/// whose `Report ID` is `report_id`, in the order [`main_items`] yields them, each with its first
/// bit from the start of the report's data. A device that numbers no reports has one report of
/// each kind, whose `report_id` is `None`. Fields of the report's data are packed one after
/// another, least significant bit first, so each starts where the field before it ended; fields
/// of another report or another kind take no room in this one.
///
/// `report` is what [`ReportFieldPosition::values`] reads: the whole report, its ID byte first
/// when there is one. A caller that receives a report reads its first byte as the ID when the
/// descriptor numbers its reports, and passes that ID here.
///
/// # Errors
///
/// The [`ReportDescriptorError`] [`main_items`] refuses, in its place, which ends the read.
///
/// # Examples
///
/// A descriptor whose report 1 is two bytes and report 2 one byte, with a third byte for report 1
/// after report 2: each report restarts at bit 0, and report 1 goes on where it stopped.
/// ```
/// use universal_serial_bus_host::human_interface_device::{FieldKind, report_fields};
///
/// let report_descriptor = [
///     0x85, 0x01, 0x75, 0x08, 0x95, 0x02, 0x81, 0x02, // report 1: two bytes
///     0x85, 0x02, 0x75, 0x08, 0x95, 0x01, 0x81, 0x02, // report 2: one byte
///     0x85, 0x01, 0x75, 0x08, 0x95, 0x01, 0x81, 0x02, // report 1: one more byte
/// ];
/// let offsets: Vec<u64> = report_fields(&report_descriptor, FieldKind::Input, Some(1))
///     .map(|position| position.unwrap().bit_offset())
///     .collect();
/// assert_eq!(offsets, [0, 16]);
/// let second: Vec<u64> = report_fields(&report_descriptor, FieldKind::Input, Some(2))
///     .map(|position| position.unwrap().bit_offset())
///     .collect();
/// assert_eq!(second, [0]);
/// ```
pub fn report_fields(
    report_descriptor: &[u8],
    kind: FieldKind,
    report_id: Option<u8>,
) -> ReportFields<'_> {
    ReportFields {
        items: main_items(report_descriptor),
        kind,
        report_id,
        bit_offset: 0,
        finished: false,
    }
}

impl<'a> Iterator for ReportFields<'a> {
    type Item = Result<ReportFieldPosition<'a>, ReportDescriptorError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.finished {
            return None;
        }
        loop {
            match self.items.next() {
                None => {
                    self.finished = true;
                    return None;
                }
                Some(Err(refusal)) => {
                    self.finished = true;
                    return Some(Err(refusal));
                }
                Some(Ok(MainItem::Field(field))) => {
                    if field.kind != self.kind || field.report_id != self.report_id {
                        continue;
                    }
                    let bit_offset = self.bit_offset;
                    let field_bits =
                        u64::from(field.report_size_bits) * u64::from(field.report_count);
                    self.bit_offset = self.bit_offset.saturating_add(field_bits);
                    return Some(Ok(ReportFieldPosition { field, bit_offset }));
                }
                Some(Ok(_)) => {}
            }
        }
    }
}

impl core::iter::FusedIterator for ReportFields<'_> {}

/// **Why a report's bytes did not hold a field's values.** Each names the fact a person at the
/// bench needs.
///
/// A later release may add a refusal, or a field to one, so a `match` on it ends in a wildcard
/// arm and a pattern on a variant's fields ends in `..`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ReportValueError {
    /// The field belongs to a numbered report, and the buffer is empty or starts with another
    /// report's ID.
    #[non_exhaustive]
    WrongReportId {
        /// The ID of the field's report.
        expected: u8,
        /// The buffer's first byte, or `None` when it holds none.
        received: Option<u8>,
    },
    /// The buffer is shorter than the field's last bit: at least one value is not there.
    #[non_exhaustive]
    ReportTooShort {
        /// How many bytes the buffer holds.
        received_bytes: usize,
        /// How many bytes the field's last bit needs, its report ID byte included.
        needed_bytes: usize,
    },
    /// A value takes more than [`MAXIMUM_VALUE_BITS`] bits, which this crate does not read.
    #[non_exhaustive]
    ValueTooWide {
        /// The field's `Report Size`.
        report_size_bits: u32,
    },
}

/// One line in lower case with no closing period, naming the field a variant carries.
impl core::fmt::Display for ReportValueError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::WrongReportId { expected, received } => match received {
                Some(received) => write!(
                    f,
                    "the report id {received} is not the field's report id {expected}"
                ),
                None => write!(f, "the report holds no report id byte, not {expected}"),
            },
            Self::ReportTooShort {
                received_bytes,
                needed_bytes,
            } => write!(
                f,
                "the report holds {received_bytes} bytes, and the field needs {needed_bytes}"
            ),
            Self::ValueTooWide { report_size_bits } => write!(
                f,
                "the field's {report_size_bits} bits are wider than the {MAXIMUM_VALUE_BITS} this crate reads"
            ),
        }
    }
}

/// None of the refusals wraps another, so `source` is `None` for every variant.
impl core::error::Error for ReportValueError {}
