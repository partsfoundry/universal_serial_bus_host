//! **Report layouts and the values in a report** (HID 1.11 section 8): where each field of a
//! report starts, and how to read its values from the report a device sent.
//! [`report_field_locations`] lays out one report of one kind at a time, and
//! [`ReportFieldLocation::values`] reads a field's values signed or unsigned by its logical
//! minimum, refusing a report too short for it. The parent module,
//! [`human_interface_device`](super), parses the descriptor these read.

use super::{FieldKind, MainItem, MainItems, ReportDescriptorError, ReportField, main_items};

/// **Where one field sits in its report**, as [`report_field_locations`] gives it: the field and
/// the bit its first value starts at. Only [`report_field_locations`] builds one, and its fields
/// are private, each read through a method named for it.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
#[doc(alias = "hid_location")]
pub struct ReportFieldLocation<'a> {
    /// The field at that place.
    pub(super) field: ReportField<'a>,
    /// The first bit of the field's first value, from the first bit after the report ID byte when
    /// the report has one, else from the report's first bit.
    pub(super) offset_bits: u64,
}

impl<'a> ReportFieldLocation<'a> {
    /// The field at that place.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn field(&self) -> ReportField<'a> {
        self.field
    }

    /// The first bit of the field's first value, from the first bit after the report ID byte when
    /// the report has one, else from the report's first bit. A field of `report_count` values of
    /// `report_size_bits` bits each takes the bits after it here one value at a time, so value
    /// `i` starts at `offset_bits() + i * report_size_bits`.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[must_use]
    pub const fn offset_bits(&self) -> u64 {
        self.offset_bits
    }

    /// **Read the field's values from a report.** `report` is the report as the device sent it,
    /// its report ID byte first when [`ReportField::report_id`] is `Some`. Each value is read
    /// signed when [`ReportField::logical_minimum`] is negative and unsigned otherwise (HID 1.11
    /// sections 5.8 and 6.2.2.7), least significant bit first, across byte boundaries. A field
    /// whose `report_size_bits` is zero reads as zero. A value is not checked against the logical
    /// range: a Null State field's out-of-range value (a hat switch's 15, HID 1.11 section
    /// 6.2.2.5) is returned as read, for the caller to test with [`ReportField::flags`].
    ///
    /// # Errors
    ///
    /// [`ReportValueError::WrongReportId`] when the field's report starts another ID or is empty;
    /// [`ReportValueError::ReportTooShort`] when the bytes after the ID are too few for every
    /// value's bits; [`ReportValueError::ValueTooWide`] when a value takes over 32 bits.
    ///
    /// # Examples
    /// QEMU's `usb-mouse` motion field in a report the device sent: five right, three up.
    /// ```
    /// use universal_serial_bus_host::human_interface_device::{FieldKind, report_field_locations};
    ///
    /// # fn main() -> Result<(), Box<dyn core::error::Error>> {
    /// let report_descriptor = [
    ///     0x05, 0x01, 0x09, 0x02, 0xa1, 0x01, 0x09, 0x01, 0xa1, 0x00, //
    ///     0x05, 0x09, 0x19, 0x01, 0x29, 0x05, 0x15, 0x00, 0x25, 0x01, //
    ///     0x95, 0x05, 0x75, 0x01, 0x81, 0x02, 0x95, 0x01, 0x75, 0x03, 0x81, 0x01, //
    ///     0x05, 0x01, 0x09, 0x30, 0x09, 0x31, 0x09, 0x38, //
    ///     0x15, 0x81, 0x25, 0x7f, 0x75, 0x08, 0x95, 0x03, 0x81, 0x06, //
    /// ];
    /// let motion = report_field_locations(&report_descriptor, FieldKind::Input, None)
    ///     .filter_map(Result::ok)
    ///     .nth(2)
    ///     .expect("the third input field");
    /// assert_eq!(motion.offset_bits(), 8);
    /// let motion_values = motion.values(&[0x00, 0x05, 0xfd, 0x00])?;
    /// assert_eq!(motion_values.len(), 3);
    /// let values: Vec<i64> = motion_values.take(3).collect();
    /// assert_eq!(values, [5, -3, 0]);
    /// # Ok(())
    /// # }
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "hid_get_data", alias = "hid_field_extract")]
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
        let needed_bits = self.offset_bits.saturating_add(field_bits);
        let payload_bits = (payload.len() as u64).saturating_mul(8);
        if needed_bits > payload_bits {
            let needed_payload_bytes = needed_bits.saturating_add(7) / 8;
            let report_id_bytes = u64::from(self.field.report_id.is_some());
            let needed_bytes =
                usize::try_from(needed_payload_bytes.saturating_add(report_id_bytes))
                    .unwrap_or(usize::MAX);
            return Err(ReportValueError::ReportTooShort {
                received_length_bytes: report.len(),
                needed_bytes,
            });
        }
        Ok(ReportValues {
            payload,
            offset_bits: self.offset_bits,
            report_size_bits: self.field.report_size_bits,
            report_count: self.field.report_count,
            next: 0,
            signed: self.field.logical_minimum < 0,
        })
    }
}

/// **The values of one field, one at a time**, as [`ReportFieldLocation::values`] reads them.
/// They count exactly [`ReportField::report_count`] and are read only as the iterator advances.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone)]
pub struct ReportValues<'a> {
    /// The report's bytes after its ID, which the layout was checked against.
    payload: &'a [u8],
    /// The first bit of the first value.
    offset_bits: u64,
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
        let offset_bits =
            self.offset_bits + u64::from(self.next) * u64::from(self.report_size_bits);
        self.next += 1;
        Some(read_value(
            self.payload,
            offset_bits,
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

/// The widest value this crate reads. OpenBSD's `hid_get_data_sub` clamps a field to it, where
/// this crate refuses one wider
/// (`sys/dev/hid/hid.c` at `openbsd/src@67bfa48e18f3f4f81c6fac4fde6b56b5a5ffc2c1`).
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const MAXIMUM_VALUE_BITS: u32 = 32;

/// The value at `offset_bits` of `payload`, `size` bits wide, signed or unsigned. The caller has
/// checked that the bytes it reads are in the payload and that `size` is at most
/// [`MAXIMUM_VALUE_BITS`], so every index here is in bounds.
fn read_value(payload: &[u8], offset_bits: u64, size: u32, signed: bool) -> i64 {
    if size == 0 {
        return 0;
    }
    let first_byte = (offset_bits / 8) as usize;
    let shift = (offset_bits % 8) as u32;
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

/// **One report's fields, in the order they are packed**, as [`report_field_locations`] reads
/// them. After a refusal it yields nothing more.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone)]
pub struct ReportFieldLocations<'a> {
    pub(super) items: MainItems<'a>,
    pub(super) kind: FieldKind,
    pub(super) report_id: Option<u8>,
    pub(super) offset_bits: u64,
    pub(super) finished: bool,
}

/// **Compute where each field of one report starts** (HID 1.11 section 8): the fields of `kind`
/// whose `Report ID` is `report_id`, in the order [`main_items`] yields them, each with its first
/// bit from the start of the report's data. A device that numbers no reports has one report of
/// each kind, whose `report_id` is `None`. Fields of the report's data are packed one after
/// another, least significant bit first, so each starts where the field before it ended; fields
/// of another report or another kind take no room in this one.
///
/// `report` is what [`ReportFieldLocation::values`] reads: the whole report, its ID byte first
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
/// use universal_serial_bus_host::human_interface_device::{FieldKind, report_field_locations};
///
/// let report_descriptor = [
///     0x85, 0x01, 0x75, 0x08, 0x95, 0x02, 0x81, 0x02, // report 1: two bytes
///     0x85, 0x02, 0x75, 0x08, 0x95, 0x01, 0x81, 0x02, // report 2: one byte
///     0x85, 0x01, 0x75, 0x08, 0x95, 0x01, 0x81, 0x02, // report 1: one more byte
/// ];
/// let offsets: Vec<u64> = report_field_locations(&report_descriptor, FieldKind::Input, Some(1))
///     .map(|location| location.unwrap().offset_bits())
///     .collect();
/// assert_eq!(offsets, [0, 16]);
/// let second: Vec<u64> = report_field_locations(&report_descriptor, FieldKind::Input, Some(2))
///     .map(|location| location.unwrap().offset_bits())
///     .collect();
/// assert_eq!(second, [0]);
/// ```
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "hid_locate")]
pub fn report_field_locations(
    report_descriptor: &[u8],
    kind: FieldKind,
    report_id: Option<u8>,
) -> ReportFieldLocations<'_> {
    ReportFieldLocations {
        items: main_items(report_descriptor),
        kind,
        report_id,
        offset_bits: 0,
        finished: false,
    }
}

impl<'a> Iterator for ReportFieldLocations<'a> {
    type Item = Result<ReportFieldLocation<'a>, ReportDescriptorError>;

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
                    let offset_bits = self.offset_bits;
                    let field_bits =
                        u64::from(field.report_size_bits) * u64::from(field.report_count);
                    self.offset_bits = self.offset_bits.saturating_add(field_bits);
                    return Some(Ok(ReportFieldLocation { field, offset_bits }));
                }
                Some(Ok(_)) => {}
            }
        }
    }
}

impl core::iter::FusedIterator for ReportFieldLocations<'_> {}

/// **Why a report's bytes did not hold a field's values.** Each names the fact a person at the
/// bench needs.
///
/// A later release may add a refusal, or a field to one, so a `match` on it ends in a wildcard
/// arm and a pattern on a variant's fields ends in `..`.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ReportValueError {
    /// The field belongs to a numbered report, and the buffer is empty or starts with another
    /// report's ID.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    WrongReportId {
        /// The ID of the field's report.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        expected: u8,
        /// The buffer's first byte, or `None` when it holds none.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        received: Option<u8>,
    },
    /// The buffer is shorter than the field's last bit: at least one value is not there.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    ReportTooShort {
        /// How many bytes the buffer holds.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        received_length_bytes: usize,
        /// How many bytes the field's last bit needs, its report ID byte included.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        needed_bytes: usize,
    },
    /// A value takes more than [`MAXIMUM_VALUE_BITS`] bits, which this crate does not read.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    ValueTooWide {
        /// The field's `Report Size`.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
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
                received_length_bytes,
                needed_bytes,
            } => write!(
                f,
                "the report holds {received_length_bytes} bytes, and the field needs {needed_bytes}"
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

#[cfg(kani)]
mod verification {
    use super::{FieldKind, MAXIMUM_VALUE_BITS, ReportField, ReportFieldLocation};

    /// The value of `size` bits at `offset_bits` of `payload`, read one bit at a time, least
    /// significant first, and sign-extended from its top bit when `signed`: HID 1.11 section 5.8
    /// in its plainest form, for the harness below to compare the reader with. It walks every bit
    /// of the payload and keeps those inside the value, so no byte index depends on the offset.
    fn value_read_bit_by_bit(payload: &[u8], offset_bits: u64, size: u32, signed: bool) -> i64 {
        let end_bits = offset_bits + u64::from(size);
        let mut value = 0_i64;
        for (index, byte) in payload.iter().enumerate() {
            for bit_in_byte in 0..8_u64 {
                let at = index as u64 * 8 + bit_in_byte;
                if at >= offset_bits && at < end_bits && (byte >> bit_in_byte) & 1 == 1 {
                    value += 1_i64 << (at - offset_bits);
                }
            }
        }
        if signed && size > 0 && value >= 1_i64 << (size - 1) {
            value -= 1_i64 << size;
        }
        value
    }

    /// Falsification: replayable `falsifications/human_interface_device.report_values.verification.each_value_is_the_value_read_bit_by_bit.patch`
    /// **A one-value field's value is the value read one bit at a time**: for any six bytes of
    /// report data, after a report ID byte or with none, and any one-value field of 0 to 32 bits
    /// starting at any bit of the first two bytes, signed or not, the value equals the bit-by-bit
    /// model's. The value starts at every shift 0 to 7 within its byte, so each width is read
    /// across every byte boundary it can cross. The values after a field's first are the next
    /// harness's.
    #[kani::proof]
    #[kani::unwind(9)]
    fn each_value_is_the_value_read_bit_by_bit() {
        let bytes: [u8; 7] = kani::any();
        let numbered: bool = kani::any();
        let report_id = numbered.then_some(bytes[0]);
        let (report, payload) = if numbered {
            (&bytes[..], &bytes[1..])
        } else {
            (&bytes[..6], &bytes[..6])
        };
        let report_size_bits: u32 = kani::any();
        kani::assume(report_size_bits <= MAXIMUM_VALUE_BITS);
        let offset_bits: u64 = kani::any();
        kani::assume(offset_bits < 16);
        let signed: bool = kani::any();
        let field = ReportField {
            kind: FieldKind::Input,
            flags: 0,
            report_id,
            report_size_bits,
            report_count: 1,
            logical_minimum: if signed { -1 } else { 0 },
            logical_maximum: 1,
            physical_minimum: 0,
            physical_maximum: 0,
            unit_exponent: 0,
            unit: 0,
            local_items: &[],
            usage_page: 0,
            usage_count: 0,
        };
        let location = ReportFieldLocation { field, offset_bits };
        let mut values = location
            .values(report)
            .expect("a 32-bit value from bit 15 ends inside six bytes after the ID");
        let value = values.next().expect("the field's one value");
        let expected = value_read_bit_by_bit(payload, offset_bits, report_size_bits, signed);
        assert!(value == expected, "the value read bit by bit");
        assert!(values.next().is_none(), "exactly the field's count");
        // Not vacuous: a 32-bit value at the widest shift, and a negative narrow one.
        kani::cover!(report_size_bits == 32 && offset_bits == 15);
        kani::cover!(signed && report_size_bits == 5 && value < 0);
        kani::cover!(numbered && report_size_bits == 32 && offset_bits == 15);
    }

    /// Falsification: replayable `falsifications/human_interface_device.report_values.verification.every_later_value_is_the_value_read_bit_by_bit.patch`
    /// **Every value of a field is the value read one bit at a time at its own place**: for any
    /// nine bytes of report data and any field of one to eight values, each 0 to 32 bits, that
    /// fits in the nine bytes from a first value at any bit of the first byte, signed or not, the
    /// reader yields this. At any index `i` below the count, the value equals the bit-by-bit
    /// model's at `offset_bits + i * report_size_bits`, and the step leaves the reader exactly as
    /// one started at `i + 1`. At the count it yields nothing. A reader from
    /// [`ReportFieldLocation::values`] starts at index 0, so by induction on the index every value
    /// it yields is the model's, and it yields exactly `report_count` of them.
    #[kani::proof]
    #[kani::unwind(10)]
    fn every_later_value_is_the_value_read_bit_by_bit() {
        let payload: [u8; 9] = kani::any();
        let report_size_bits: u32 = kani::any();
        kani::assume(report_size_bits <= MAXIMUM_VALUE_BITS);
        let report_count: u32 = kani::any();
        kani::assume((1..=8).contains(&report_count));
        let offset_bits: u64 = kani::any();
        kani::assume(offset_bits < 8);
        kani::assume(offset_bits + u64::from(report_size_bits) * u64::from(report_count) <= 72);
        let index: u32 = kani::any();
        kani::assume(index <= report_count);
        let signed: bool = kani::any();
        let field = ReportField {
            kind: FieldKind::Input,
            flags: 0,
            report_id: None,
            report_size_bits,
            report_count,
            logical_minimum: if signed { -1 } else { 0 },
            logical_maximum: 1,
            physical_minimum: 0,
            physical_maximum: 0,
            unit_exponent: 0,
            unit: 0,
            local_items: &[],
            usage_page: 0,
            usage_count: 0,
        };
        let location = ReportFieldLocation { field, offset_bits };
        let mut values = location
            .values(&payload)
            .expect("the field ends inside nine bytes");
        assert!(values.next == 0, "the reader starts at the first value");
        values.next = index;
        if index == report_count {
            assert!(values.next().is_none(), "no value past the count");
            kani::cover!(report_count == 8);
            return;
        }
        let value = values
            .next()
            .expect("a value at every index below the count");
        let expected = value_read_bit_by_bit(
            &payload,
            offset_bits + u64::from(index) * u64::from(report_size_bits),
            report_size_bits,
            signed,
        );
        assert!(
            value == expected,
            "the value read bit by bit at its own place"
        );
        assert!(
            values.next == index + 1
                && values.offset_bits == offset_bits
                && values.report_size_bits == report_size_bits
                && values.report_count == report_count
                && values.signed == signed
                && core::ptr::eq(values.payload, &payload[..]),
            "the step leaves the reader as if started at the next index"
        );
        // Not vacuous: a 32-bit second value, and a narrow value well inside a field.
        kani::cover!(index == 1 && report_size_bits == 32);
        kani::cover!(index >= 2 && report_size_bits == 5 && offset_bits == 7);
        kani::cover!(signed && index == 7 && value < 0);
    }
}
