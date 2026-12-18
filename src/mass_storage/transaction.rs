//! The bulk-only transaction state machine: one command from its wrapper to its status, with the
//! stall clears of figure 2 and the reset recovery of section 5.3.4.

use super::{
    COMMAND_BLOCK_WRAPPER_BYTES, COMMAND_STATUS_WRAPPER_BYTES, COMMAND_STATUS_WRAPPER_SIGNATURE,
    CommandBlockWrapper, CommandStatus, CommandStatusError,
};
use crate::request::Direction;

/// The most actions a [`BulkOnlyTransaction`] asks for before it returns [`Action::Done`]: the
/// wrapper, the data stage, a clear of a stalled data endpoint, a status read, a clear of bulk
/// `IN`, the second status read, and the three steps of reset recovery. Whatever the device and
/// the caller report, the tenth action at the latest is [`Action::Done`].
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
pub const MAXIMUM_TRANSACTION_ACTIONS: usize = 9;

/// The signature some devices put in their status in place of `USBS`: the bytes `USBU`, which
/// OpenBSD's and FreeBSD's drivers accept from the devices they list. Read only when
/// [`WireTolerances::accept_alternate_status_signature`] is set.
const ALTERNATE_COMMAND_STATUS_WRAPPER_SIGNATURE: u32 = 0x5542_5355;

/// **The next thing the caller does for a [`BulkOnlyTransaction`]**, and the last: one transfer
/// on the device's bulk endpoints or its default control endpoint, or [`Action::Done`] with the
/// outcome. The caller performs the action and hands its result to
/// [`BulkOnlyTransaction::complete`] as a [`Completion`].
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Send these 31 bytes on the bulk `OUT` endpoint (section 5.3.1). Complete it with
    /// [`Completion::Transferred`] and the count sent.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "CBW")]
    SendCommandBlockWrapper {
        /// The wrapper, as [`CommandBlockWrapper::to_le_bytes`] lays it out.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        bytes: [u8; COMMAND_BLOCK_WRAPPER_BYTES],
    },
    /// Move `length_bytes` bytes in `direction`, on bulk `IN` for [`Direction::DeviceToHost`] and on bulk
    /// `OUT` for [`Direction::HostToDevice`] (section 5.3.2). Complete it with
    /// [`Completion::Transferred`] and the count moved, which may be fewer.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    TransferData {
        /// Which way the data moves.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        direction: Direction,
        /// How many bytes the wrapper asked for, `dCBWDataTransferLength`.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        length_bytes: u32,
    },
    /// Read the 13-byte status on the bulk `IN` endpoint (section 5.3.3). Complete it with
    /// [`Completion::Received`] and the bytes that arrived.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "CSW")]
    ReadCommandStatusWrapper,
    /// Clear the halt on the bulk endpoint of `direction`: bulk `IN` for
    /// [`Direction::DeviceToHost`], bulk `OUT` for [`Direction::HostToDevice`]. The request is
    /// [`SetupPacket::clear_endpoint_halt`](crate::request::SetupPacket::clear_endpoint_halt) on
    /// the default control endpoint. Complete it with [`Completion::Transferred`] of 0 bytes.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "CLEAR_FEATURE")]
    #[doc(alias = "ENDPOINT_HALT")]
    ClearHalt {
        /// Which bulk endpoint.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        direction: Direction,
    },
    /// Send the class request Bulk-Only Mass Storage Reset, built by
    /// [`bulk_only_mass_storage_reset`](super::bulk_only_mass_storage_reset), on the default
    /// control endpoint (section 3.1). Complete it with [`Completion::Transferred`] of 0 bytes.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    BulkOnlyMassStorageReset,
    /// The transaction is over. Every later call answers the same.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Done(TransactionOutcome),
}

/// **What came of the caller's last action**, handed to [`BulkOnlyTransaction::complete`]. A
/// completion of a kind the action does not take, such as [`Completion::Received`] for the data
/// stage, counts as [`Completion::Failed`].
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Completion<'a> {
    /// The transfer finished and moved `length_bytes` bytes: the wrapper send, the data stage, or a
    /// control request (0 bytes).
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Transferred {
        /// How many bytes it moved.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        length_bytes: u32,
    },
    /// The status read finished, and these bytes arrived.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Received {
        /// The bytes, whatever their count; the machine checks them.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        reply: &'a [u8],
    },
    /// The endpoint answered with a STALL handshake.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Stalled,
    /// Any other error: a timeout, a babble, a device that went away.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    Failed,
}

/// **The three departures from the specification a caller may allow**, each for devices that
/// break one rule of section 6.3 and are otherwise sound. OpenBSD's `umass` driver carries the
/// same three as quirks. [`WireTolerances::default`] allows none, which is the specification.
///
/// A later release may add a tolerance, so a caller starts from [`WireTolerances::default`] and
/// sets the fields it wants:
///
/// ```
/// use universal_serial_bus_host::mass_storage::WireTolerances;
///
/// let mut tolerances = WireTolerances::default();
/// tolerances.ignore_residue = true;
/// assert!(!tolerances.accept_wrong_status_tag);
/// ```
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct WireTolerances {
    /// Take a status signed `USBU` (0x55425355) as signed `USBS`. Any other wrong signature is
    /// still refused.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "WRONG_CSWSIG")]
    pub accept_alternate_status_signature: bool,
    /// Take a status with any tag as the answer to this command.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "WRONG_CSWTAG")]
    pub accept_wrong_status_tag: bool,
    /// Disregard the residue the device reports and take the bytes the data stage did not move
    /// instead: the length asked for less the count of [`Completion::Transferred`], or the whole
    /// length after a stalled data stage, whose count the caller does not report.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[doc(alias = "IGNORE_RESIDUE")]
    pub ignore_residue: bool,
}

/// **How a [`BulkOnlyTransaction`] ended.**
///
/// A later release may add an outcome, or a field to one, so a `match` on it ends in a wildcard
/// arm and a pattern on a variant's fields ends in `..`.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum TransactionOutcome {
    /// The device returned status 0, command passed.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    Passed {
        /// The bytes of the data stage the device did not process (`dCSWDataResidue`), no more
        /// than the length asked for.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        #[doc(alias = "dCSWDataResidue")]
        residue_bytes: u32,
    },
    /// The device returned status 1, command failed. The transport is sound; the caller asks the
    /// command set why, which for SCSI means reading the device's sense data.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    Failed {
        /// As for [`TransactionOutcome::Passed`].
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        #[doc(alias = "dCSWDataResidue")]
        residue_bytes: u32,
    },
    /// The transport broke and reset recovery ran with every step answered. The device is ready
    /// for the next command, and what this one did is unknown.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    Recovered {
        /// Why the reset ran.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        reason: ResetReason,
    },
    /// The transport broke, and a step of reset recovery stalled or failed too. The device's state
    /// is unknown; the caller resets the port and enumerates the device again.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    PortResetNeeded {
        /// Why the reset ran.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        reason: ResetReason,
    },
}

/// **Why a [`BulkOnlyTransaction`] ran reset recovery.**
///
/// A later release may add a reason, or a field to one, so a `match` on it ends in a wildcard arm
/// and a pattern on a variant's fields ends in `..`.
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ResetReason {
    /// The wrapper send stalled, failed, or moved other than 31 bytes (section 5.3.1).
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    WrapperNotSent,
    /// The data stage failed other than by a stall, or reported more bytes than were asked for.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    DataStageFailed,
    /// The data endpoint stalled and the clear of its halt did not succeed.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    DataStallNotCleared,
    /// The status read failed twice, around a clear of bulk `IN` (figure 2).
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    StatusNotReceived,
    /// The status read failed and the clear of bulk `IN` did not succeed.
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    StatusStallNotCleared,
    /// The status arrived and was not valid or not meaningful (section 6.5).
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    #[non_exhaustive]
    InvalidStatus {
        /// The first rule it broke.
        /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
        error: CommandStatusError,
    },
    /// The device returned status 2, phase error (section 5.3.3.1).
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    PhaseError,
}

/// Where the transaction stands: which action it waits on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    /// The wrapper send.
    Command,
    /// The data stage.
    Data,
    /// The clear of the stalled data endpoint.
    DataClear,
    /// A status read; `retried` after a clear of bulk `IN`.
    Status { retried: bool },
    /// The clear of bulk `IN` after a failed status read.
    StatusClear,
    /// A step of reset recovery; `failed` once any step has not succeeded.
    Reset {
        step: ResetStep,
        reason: ResetReason,
        failed: bool,
    },
    /// Over.
    Done(TransactionOutcome),
}

/// The three steps of reset recovery, in the order of section 5.3.4.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ResetStep {
    ClassReset,
    ClearBulkIn,
    ClearBulkOut,
}

/// **One bulk-only transport transaction** (Bulk-Only Transport 1.0 sections 5.3 and 6.3), as a
/// state machine that performs no input or output. It asks for one [`Action`] at a time and
/// learns how it went from a [`Completion`], following the host's side of figures 1 and 2:
///
/// - A stalled data stage clears that endpoint's halt and goes on to the status.
/// - A failed status read clears bulk `IN` and reads once more.
/// - Anything else that goes wrong runs reset recovery: the class reset, then a clear of bulk
///   `IN`, then of bulk `OUT`. Each step runs whatever the last answered, so recovery never loops,
///   and a step that does not succeed ends in [`TransactionOutcome::PortResetNeeded`].
///
/// The choices follow OpenBSD's `umass` driver. The machine returns [`Action::Done`] after at most
/// [`MAXIMUM_TRANSACTION_ACTIONS`] actions, whatever it is told.
///
/// # Examples
/// A command reading 8 bytes whose data stage stalls, and whose status then reports it failed:
/// ```
/// use universal_serial_bus_host::mass_storage::{
///     Action, BulkOnlyTransaction, CommandBlockWrapper, Completion, LogicalUnit,
///     TransactionOutcome, WireTolerances,
/// };
/// use universal_serial_bus_host::request::Direction;
///
/// # fn main() -> Result<(), universal_serial_bus_host::mass_storage::CommandBlockError> {
/// let block = [0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0];
/// let wrapper = CommandBlockWrapper::new(9, 8, Direction::DeviceToHost, LogicalUnit::FIRST, &block)?;
/// let mut transaction = BulkOnlyTransaction::new(wrapper, WireTolerances::default());
/// assert!(matches!(transaction.action(), Action::SendCommandBlockWrapper { .. }));
/// let data = transaction.complete(Completion::Transferred { length_bytes: 31 });
/// assert_eq!(data, Action::TransferData { direction: Direction::DeviceToHost, length_bytes: 8 });
/// let clear = transaction.complete(Completion::Stalled);
/// assert_eq!(clear, Action::ClearHalt { direction: Direction::DeviceToHost });
/// let status = transaction.complete(Completion::Transferred { length_bytes: 0 });
/// assert_eq!(status, Action::ReadCommandStatusWrapper);
/// let reply = [0x55, 0x53, 0x42, 0x53, 9, 0, 0, 0, 8, 0, 0, 0, 1];
/// let done = transaction.complete(Completion::Received { reply: &reply });
/// assert!(matches!(done, Action::Done(TransactionOutcome::Failed { residue_bytes: 8, .. })));
/// # Ok(())
/// # }
/// ```
/// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
#[doc(alias = "BBB")]
#[doc(alias = "BOT")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BulkOnlyTransaction {
    /// The command.
    wrapper: CommandBlockWrapper,
    /// The departures the caller allows.
    tolerances: WireTolerances,
    /// The bytes the data stage moved, at most the wrapper's length.
    transferred_length_bytes: u32,
    /// Where it stands.
    state: State,
}

impl BulkOnlyTransaction {
    /// Start the transaction for `wrapper`. Its first action is
    /// [`Action::SendCommandBlockWrapper`].
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::mass_storage::{
    ///     Action, BulkOnlyTransaction, CommandBlockWrapper, LogicalUnit, WireTolerances,
    /// };
    /// use universal_serial_bus_host::request::Direction;
    ///
    /// let unit = LogicalUnit::FIRST;
    /// let test_unit_ready = CommandBlockWrapper::new(1, 0, Direction::HostToDevice, unit, &[0; 6]);
    /// let first = test_unit_ready
    ///     .map(|w| BulkOnlyTransaction::new(w, WireTolerances::default()).action());
    /// assert!(matches!(first, Ok(Action::SendCommandBlockWrapper { .. })));
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn new(wrapper: CommandBlockWrapper, tolerances: WireTolerances) -> BulkOnlyTransaction {
        BulkOnlyTransaction {
            wrapper,
            tolerances,
            transferred_length_bytes: 0,
            state: State::Command,
        }
    }

    /// The action the transaction waits on, or [`Action::Done`] once it is over. Calling it again
    /// without a [`BulkOnlyTransaction::complete`] answers the same.
    ///
    /// # Examples
    ///
    /// ```
    /// use universal_serial_bus_host::mass_storage::{
    ///     BulkOnlyTransaction, CommandBlockWrapper, LogicalUnit, WireTolerances,
    /// };
    /// use universal_serial_bus_host::request::Direction;
    ///
    /// let unit = LogicalUnit::FIRST;
    /// let wrapper = CommandBlockWrapper::new(1, 0, Direction::HostToDevice, unit, &[0; 6]);
    /// let same = wrapper.map(|w| {
    ///     let transaction = BulkOnlyTransaction::new(w, WireTolerances::default());
    ///     transaction.action() == transaction.action()
    /// });
    /// assert_eq!(same, Ok(true));
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn action(&self) -> Action {
        match self.state {
            State::Command => Action::SendCommandBlockWrapper {
                bytes: self.wrapper.to_le_bytes(),
            },
            State::Data => Action::TransferData {
                direction: self.wrapper.direction,
                length_bytes: self.wrapper.data_transfer_length_bytes,
            },
            State::DataClear => Action::ClearHalt {
                direction: self.wrapper.direction,
            },
            State::Status { .. } => Action::ReadCommandStatusWrapper,
            State::StatusClear => Action::ClearHalt {
                direction: Direction::DeviceToHost,
            },
            State::Reset { step, .. } => match step {
                ResetStep::ClassReset => Action::BulkOnlyMassStorageReset,
                ResetStep::ClearBulkIn => Action::ClearHalt {
                    direction: Direction::DeviceToHost,
                },
                ResetStep::ClearBulkOut => Action::ClearHalt {
                    direction: Direction::HostToDevice,
                },
            },
            State::Done(outcome) => Action::Done(outcome),
        }
    }

    /// **Report how the last action went**, and learn the next one. Once the transaction is over,
    /// every completion is ignored and the answer stays [`Action::Done`].
    ///
    /// # Examples
    ///
    /// A wrapper send that stalls runs reset recovery, and a recovery whose steps all succeed
    /// ends in [`TransactionOutcome::Recovered`]:
    /// ```
    /// use universal_serial_bus_host::mass_storage::{
    ///     Action, BulkOnlyTransaction, CommandBlockWrapper, Completion, LogicalUnit, ResetReason,
    ///     TransactionOutcome, WireTolerances,
    /// };
    /// use universal_serial_bus_host::request::Direction;
    ///
    /// # fn main() -> Result<(), universal_serial_bus_host::mass_storage::CommandBlockError> {
    /// let unit = LogicalUnit::FIRST;
    /// let wrapper = CommandBlockWrapper::new(1, 0, Direction::HostToDevice, unit, &[0; 6])?;
    /// let mut transaction = BulkOnlyTransaction::new(wrapper, WireTolerances::default());
    /// assert_eq!(transaction.complete(Completion::Stalled), Action::BulkOnlyMassStorageReset);
    /// let answered = Completion::Transferred { length_bytes: 0 };
    /// let bulk_in = Action::ClearHalt { direction: Direction::DeviceToHost };
    /// assert_eq!(transaction.complete(answered), bulk_in);
    /// let bulk_out = Action::ClearHalt { direction: Direction::HostToDevice };
    /// assert_eq!(transaction.complete(answered), bulk_out);
    /// let done = transaction.complete(answered);
    /// assert!(matches!(
    ///     done,
    ///     Action::Done(TransactionOutcome::Recovered { reason: ResetReason::WrapperNotSent, .. })
    /// ));
    /// # Ok(())
    /// # }
    /// ```
    /// Name: ratified 2026-12-17 (calef, partsfoundry/universal_serial_bus_host#159).
    pub fn complete(&mut self, completion: Completion<'_>) -> Action {
        self.state = match self.state {
            State::Command => self.after_command(completion),
            State::Data => self.after_data(completion),
            State::DataClear => after_clear(completion, false, ResetReason::DataStallNotCleared),
            State::Status { retried } => self.after_status(completion, retried),
            State::StatusClear => after_clear(completion, true, ResetReason::StatusStallNotCleared),
            State::Reset {
                step,
                reason,
                failed,
            } => after_reset_step(step, reason, failed || !is_control_success(completion)),
            State::Done(outcome) => State::Done(outcome),
        };
        self.action()
    }

    /// After the wrapper send: the data stage, or the status when there is none.
    fn after_command(&self, completion: Completion<'_>) -> State {
        match completion {
            Completion::Transferred { length_bytes }
                if length_bytes as usize == COMMAND_BLOCK_WRAPPER_BYTES =>
            {
                if self.wrapper.data_transfer_length_bytes == 0 {
                    State::Status { retried: false }
                } else {
                    State::Data
                }
            }
            _ => reset(ResetReason::WrapperNotSent),
        }
    }

    /// After the data stage: the status, a clear of the stalled endpoint, or reset recovery.
    fn after_data(&mut self, completion: Completion<'_>) -> State {
        match completion {
            Completion::Transferred { length_bytes }
                if length_bytes <= self.wrapper.data_transfer_length_bytes =>
            {
                self.transferred_length_bytes = length_bytes;
                State::Status { retried: false }
            }
            Completion::Stalled => State::DataClear,
            _ => reset(ResetReason::DataStageFailed),
        }
    }

    /// After a status read: the outcome, a clear of bulk `IN` and one more read, or reset
    /// recovery.
    fn after_status(&self, completion: Completion<'_>, retried: bool) -> State {
        let Completion::Received { reply } = completion else {
            return if retried {
                reset(ResetReason::StatusNotReceived)
            } else {
                State::StatusClear
            };
        };
        match self.check_status(reply) {
            Ok(CommandStatus::Passed { residue_bytes }) => {
                State::Done(TransactionOutcome::Passed { residue_bytes })
            }
            Ok(CommandStatus::Failed { residue_bytes }) => {
                State::Done(TransactionOutcome::Failed { residue_bytes })
            }
            Ok(CommandStatus::PhaseError) => reset(ResetReason::PhaseError),
            Err(error) => reset(ResetReason::InvalidStatus { error }),
        }
    }

    /// The wrapper's status check, on a copy of the reply with the caller's tolerances applied.
    fn check_status(&self, reply: &[u8]) -> Result<CommandStatus, CommandStatusError> {
        let Ok(mut bytes) = <[u8; COMMAND_STATUS_WRAPPER_BYTES]>::try_from(reply) else {
            return self.wrapper.check_status(reply);
        };
        let tolerances = self.tolerances;
        let signature = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        if tolerances.accept_alternate_status_signature
            && signature == ALTERNATE_COMMAND_STATUS_WRAPPER_SIGNATURE
        {
            bytes[0..4].copy_from_slice(&COMMAND_STATUS_WRAPPER_SIGNATURE.to_le_bytes());
        }
        if tolerances.accept_wrong_status_tag {
            bytes[4..8].copy_from_slice(&self.wrapper.tag.to_le_bytes());
        }
        if tolerances.ignore_residue {
            let remaining_bytes =
                self.wrapper.data_transfer_length_bytes - self.transferred_length_bytes;
            bytes[8..12].copy_from_slice(&remaining_bytes.to_le_bytes());
        }
        self.wrapper.check_status(&bytes)
    }
}

/// Whether a control request (a clear of a halt, the class reset) succeeded: it moves no data.
fn is_control_success(completion: Completion<'_>) -> bool {
    matches!(completion, Completion::Transferred { length_bytes: 0 })
}

/// After a clear of a stalled endpoint: the status read, its retry when `retried`, or reset
/// recovery for `reason`.
fn after_clear(completion: Completion<'_>, retried: bool, reason: ResetReason) -> State {
    if is_control_success(completion) {
        State::Status { retried }
    } else {
        reset(reason)
    }
}

/// The first step of reset recovery for `reason`.
fn reset(reason: ResetReason) -> State {
    State::Reset {
        step: ResetStep::ClassReset,
        reason,
        failed: false,
    }
}

/// After a step of reset recovery, whatever it answered: the next step, or the outcome.
fn after_reset_step(step: ResetStep, reason: ResetReason, failed: bool) -> State {
    let next = match step {
        ResetStep::ClassReset => ResetStep::ClearBulkIn,
        ResetStep::ClearBulkIn => ResetStep::ClearBulkOut,
        ResetStep::ClearBulkOut => {
            return State::Done(if failed {
                TransactionOutcome::PortResetNeeded { reason }
            } else {
                TransactionOutcome::Recovered { reason }
            });
        }
    };
    State::Reset {
        step: next,
        reason,
        failed,
    }
}

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod verification;
