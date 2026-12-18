use super::{MAXIMUM_COLLECTION_DEPTH, MAXIMUM_SAVED_GLOBAL_STATES};

/// **Why a report descriptor was refused.** `offset_bytes` is where the refused item starts, in bytes
/// from the start of the report descriptor.
///
/// A later release may add a refusal, or a field to one, so a `match` on it ends in a wildcard
/// arm and a pattern on a variant's fields ends in `..`.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ReportDescriptorError {
    /// The item's data runs past the end of the report descriptor.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    Truncated {
        /// Where the item starts.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        offset_bytes: usize,
    },
    /// An item this module does not read: a long item (section 6.2.2.3, which defines none), an
    /// item of the reserved type 3, a tag the specification reserves, or a `Delimiter`, whose
    /// alternative usages this module does not choose between.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    UnsupportedItem {
        /// Where the item starts.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        offset_bytes: usize,
    },
    /// A `Report ID` of 0, which section 6.2.2.7 reserves, or above 255, which a report's first
    /// byte cannot hold.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    InvalidReportId {
        /// Where the item starts.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        offset_bytes: usize,
    },
    /// A `Usage Maximum` with no `Usage Minimum` waiting for it (HID 1.11 section 6.2.2.8 pairs
    /// them, the minimum first).
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    UsageMaximumWithoutMinimum {
        /// Where the maximum starts.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        offset_bytes: usize,
    },
    /// A `Usage Minimum` that no `Usage Maximum` follows before the next `Usage`, `Usage Minimum`
    /// or main item.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    UsageMinimumWithoutMaximum {
        /// Where the minimum starts.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        offset_bytes: usize,
    },
    /// A `Usage Maximum` below its `Usage Minimum`: a range that names no usage.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    UsageMaximumBelowMinimum {
        /// Where the maximum starts.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        offset_bytes: usize,
    },
    /// A range whose two ends are on different usage pages: a four-byte end carries its own page,
    /// and a shorter one takes the `Usage Page` in effect at the main item.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    UsageRangeAcrossPages {
        /// Where the range's maximum starts.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        offset_bytes: usize,
    },
    /// A `Collection` nested deeper than [`MAXIMUM_COLLECTION_DEPTH`].
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    CollectionTooDeep {
        /// Where the item starts.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        offset_bytes: usize,
    },
    /// An `End Collection` with no collection open.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    EndWithoutCollection {
        /// Where the item starts.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        offset_bytes: usize,
    },
    /// The report descriptor ended with a collection still open.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    UnclosedCollection,
    /// A `Push` with [`MAXIMUM_SAVED_GLOBAL_STATES`] global states already saved.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    TooManySavedGlobalStates {
        /// Where the item starts.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        offset_bytes: usize,
    },
    /// A `Pop` with no global state saved.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    PopWithoutPush {
        /// Where the item starts.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        offset_bytes: usize,
    },
    /// A `Collection` whose type does not fit the one byte section 6.2.2.6 gives it.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    InvalidCollectionType {
        /// Where the item starts.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        offset_bytes: usize,
    },
}

/// One line in lower case with no closing period, naming the offset where it applies.
impl core::fmt::Display for ReportDescriptorError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Truncated { offset_bytes } => {
                write!(f, "the item at byte {offset_bytes} runs past the end")
            }
            Self::UnsupportedItem { offset_bytes } => {
                write!(
                    f,
                    "the item at byte {offset_bytes} is not one this parser reads"
                )
            }
            Self::InvalidReportId { offset_bytes } => {
                write!(
                    f,
                    "the report id at byte {offset_bytes} is not between 1 and 255"
                )
            }
            Self::UsageMaximumWithoutMinimum { offset_bytes } => write!(
                f,
                "the usage maximum at byte {offset_bytes} follows no usage minimum"
            ),
            Self::UsageMinimumWithoutMaximum { offset_bytes } => write!(
                f,
                "the usage minimum at byte {offset_bytes} has no usage maximum after it"
            ),
            Self::UsageMaximumBelowMinimum { offset_bytes } => write!(
                f,
                "the usage maximum at byte {offset_bytes} is below its usage minimum"
            ),
            Self::UsageRangeAcrossPages { offset_bytes } => write!(
                f,
                "the usage range ending at byte {offset_bytes} spans two usage pages"
            ),
            Self::CollectionTooDeep { offset_bytes } => write!(
                f,
                "the collection at byte {offset_bytes} nests deeper than {MAXIMUM_COLLECTION_DEPTH}"
            ),
            Self::EndWithoutCollection { offset_bytes } => {
                write!(
                    f,
                    "the end collection at byte {offset_bytes} closes no collection"
                )
            }
            Self::UnclosedCollection => f.write_str("a collection is still open at the end"),
            Self::TooManySavedGlobalStates { offset_bytes } => write!(
                f,
                "the push at byte {offset_bytes} is past the {MAXIMUM_SAVED_GLOBAL_STATES} saved global states allowed"
            ),
            Self::PopWithoutPush { offset_bytes } => {
                write!(
                    f,
                    "the pop at byte {offset_bytes} has no saved state to restore"
                )
            }
            Self::InvalidCollectionType { offset_bytes } => {
                write!(
                    f,
                    "the collection type at byte {offset_bytes} does not fit a byte"
                )
            }
        }
    }
}

/// None of the refusals wraps another, so `source` is `None` for every variant.
impl core::error::Error for ReportDescriptorError {}
