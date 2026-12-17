//! Kani harnesses of the bulk-only transaction: for every command, every set of tolerances and
//! every sequence of completions, the machine never panics, ends within its stated number of
//! actions, and asks only for an action the transport allows at that point.

use super::super::LogicalUnit;
use super::*;

/// The longest status reply the harnesses offer: one byte past a whole status, so that the
/// lengths below, at and above 13 are all reached.
const REPLY_BYTES: usize = COMMAND_STATUS_WRAPPER_BYTES + 1;

/// The 31 bytes of a wrapper as five words, so that the harness compares two wrappers without
/// the byte loop an array comparison costs the solver.
fn words(bytes: &[u8; COMMAND_BLOCK_WRAPPER_BYTES]) -> (u128, u64, u32, u16, u8) {
    let [
        b0,
        b1,
        b2,
        b3,
        b4,
        b5,
        b6,
        b7,
        b8,
        b9,
        b10,
        b11,
        b12,
        b13,
        b14,
        b15,
        b16,
        b17,
        b18,
        b19,
        b20,
        b21,
        b22,
        b23,
        b24,
        b25,
        b26,
        b27,
        b28,
        b29,
        b30,
    ] = *bytes;
    (
        u128::from_le_bytes([
            b0, b1, b2, b3, b4, b5, b6, b7, b8, b9, b10, b11, b12, b13, b14, b15,
        ]),
        u64::from_le_bytes([b16, b17, b18, b19, b20, b21, b22, b23]),
        u32::from_le_bytes([b24, b25, b26, b27]),
        u16::from_le_bytes([b28, b29]),
        b30,
    )
}

/// A transaction for any tag, any length, either direction and any tolerances, with a one-byte
/// command block (the block's contents never steer the machine).
fn any_transaction() -> BulkOnlyTransaction {
    let direction = if kani::any() {
        Direction::DeviceToHost
    } else {
        Direction::HostToDevice
    };
    let Ok(wrapper) = CommandBlockWrapper::new(
        kani::any(),
        kani::any(),
        direction,
        LogicalUnit::FIRST,
        &[0],
    ) else {
        panic!("a one-byte block for unit 0 is always accepted")
    };
    let tolerances = WireTolerances {
        accept_alternate_status_signature: kani::any(),
        accept_wrong_status_tag: kani::any(),
        ignore_residue: kani::any(),
    };
    BulkOnlyTransaction::new(wrapper, tolerances)
}

/// Any completion: a transfer of any count, a reply of any bytes and any length up to
/// [`REPLY_BYTES`] read from `reply`, a stall, or a failure.
fn any_completion(reply: &[u8; REPLY_BYTES]) -> Completion<'_> {
    match kani::any::<u8>() {
        0 => Completion::Transferred {
            length_bytes: kani::any(),
        },
        1 => {
            let len: usize = kani::any();
            kani::assume(len <= REPLY_BYTES);
            Completion::Received {
                reply: &reply[..len],
            }
        }
        2 => Completion::Stalled,
        _ => Completion::Failed,
    }
}

/// Falsification: replayable `falsifications/mass_storage.transaction.verification.the_transaction_is_total_and_done_within_the_maximum_actions.patch`
/// **The transaction never panics and is done after at most `MAXIMUM_TRANSACTION_ACTIONS`
/// completions, and once done it stays done**, for every command, every set of tolerances and
/// every sequence of completions, replies included.
#[kani::proof]
#[kani::unwind(15)]
fn the_transaction_is_total_and_done_within_the_maximum_actions() {
    let mut transaction = any_transaction();
    let mut completed = 0;
    while !matches!(transaction.action(), Action::Done(_)) {
        assert!(
            completed < MAXIMUM_TRANSACTION_ACTIONS,
            "done within the bound"
        );
        let reply: [u8; REPLY_BYTES] = kani::any();
        transaction.complete(any_completion(&reply));
        completed += 1;
    }
    let done = transaction.action();
    let reply: [u8; REPLY_BYTES] = kani::any();
    assert!(
        transaction.complete(any_completion(&reply)) == done,
        "stays done"
    );
    kani::cover!(completed == MAXIMUM_TRANSACTION_ACTIONS);
    kani::cover!(matches!(
        done,
        Action::Done(TransactionOutcome::Passed { .. })
    ));
}

/// Falsification: replayable `falsifications/mass_storage.transaction.verification.every_action_is_one_the_transport_allows_at_that_point.patch`
/// **Every action is one the transport allows where it is asked for**, for every command, every
/// set of tolerances and every sequence of completions:
///
/// - The first action sends exactly the wrapper's 31 bytes, and only the first does.
/// - The data stage comes only second, only for a command with data, and moves the wrapper's
///   length in the wrapper's direction.
/// - A clear right after the data stage clears that stage's endpoint; one after a status read
///   clears bulk `IN`.
/// - The status is read at most twice.
/// - Reset recovery is the class reset, a clear of bulk `IN` and a clear of bulk `OUT`, in that
///   order, then the end, and a reset never starts twice.
/// - A command outcome comes only right after a status reply, with a residue within the length.
#[kani::proof]
#[kani::unwind(15)]
fn every_action_is_one_the_transport_allows_at_that_point() {
    let mut transaction = any_transaction();
    let wrapper = transaction.wrapper;
    let mut previous = transaction.action();
    let Action::SendCommandBlockWrapper { bytes } = previous else {
        panic!("the wrapper first")
    };
    assert!(
        words(&bytes) == words(&wrapper.to_le_bytes()),
        "exactly the wrapper's bytes"
    );
    let mut index = 0;
    let mut status_reads = 0;
    let mut since_reset: Option<usize> = None;
    while !matches!(previous, Action::Done(_)) {
        let reply: [u8; REPLY_BYTES] = kani::any();
        let completion = any_completion(&reply);
        let next = transaction.complete(completion);
        index += 1;
        since_reset = since_reset.map(|steps| steps + 1);
        match next {
            Action::SendCommandBlockWrapper { .. } => panic!("the wrapper only first"),
            Action::TransferData {
                direction,
                length_bytes,
            } => {
                assert!(
                    index == 1 && length_bytes != 0,
                    "the data stage only second, with data"
                );
                assert!(direction == wrapper.direction, "the wrapper's direction");
                assert!(
                    length_bytes == wrapper.data_transfer_length_bytes,
                    "the wrapper's length"
                );
            }
            Action::ClearHalt { direction } => {
                assert_clear_follows(previous, direction, wrapper.direction);
            }
            Action::ReadCommandStatusWrapper => {
                status_reads += 1;
                assert!(status_reads <= 2, "the status read at most twice");
                assert!(since_reset.is_none(), "no status read in recovery");
            }
            Action::BulkOnlyMassStorageReset => {
                assert!(since_reset.is_none(), "one reset");
                since_reset = Some(0);
            }
            Action::Done(outcome) => {
                assert_outcome_follows(outcome, previous, completion, &wrapper);
            }
        }
        if let Some(steps) = since_reset {
            assert_recovery_in_order(steps, next);
        }
        previous = next;
    }
    kani::cover!(since_reset == Some(3) && status_reads == 2);
}

/// A clear of `direction` follows `previous`: the data stage's endpoint right after the data
/// stage, bulk `IN` after a status read or the class reset, and bulk `OUT` only after bulk `IN`.
fn assert_clear_follows(previous: Action, direction: Direction, data_direction: Direction) {
    match previous {
        Action::TransferData { .. } => {
            assert!(direction == data_direction, "the data stage's endpoint");
        }
        Action::ReadCommandStatusWrapper | Action::BulkOnlyMassStorageReset => {
            assert!(direction == Direction::DeviceToHost, "bulk IN");
        }
        Action::ClearHalt { direction: earlier } => assert!(
            earlier == Direction::DeviceToHost && direction == Direction::HostToDevice,
            "bulk OUT only after bulk IN"
        ),
        _ => panic!("no clear after the wrapper or the end"),
    }
}

/// `outcome` follows `previous` and `completion`: a command outcome only from a status reply, with
/// a residue within the length, and a recovery outcome only after the clear of bulk `OUT`.
fn assert_outcome_follows(
    outcome: TransactionOutcome,
    previous: Action,
    completion: Completion<'_>,
    wrapper: &CommandBlockWrapper,
) {
    match outcome {
        TransactionOutcome::Passed { residue_bytes }
        | TransactionOutcome::Failed { residue_bytes } => {
            assert!(
                matches!(previous, Action::ReadCommandStatusWrapper),
                "a command outcome right after a status read"
            );
            assert!(
                matches!(completion, Completion::Received { .. }),
                "a command outcome only from a reply"
            );
            assert!(
                residue_bytes <= wrapper.data_transfer_length_bytes,
                "a residue within the length"
            );
        }
        TransactionOutcome::Recovered { .. } | TransactionOutcome::PortResetNeeded { .. } => {
            assert!(
                matches!(
                    previous,
                    Action::ClearHalt {
                        direction: Direction::HostToDevice
                    }
                ),
                "recovery ends with bulk OUT"
            );
        }
    }
}

/// The action `steps` after the class reset is the next step of section 5.3.4: a clear of bulk
/// `IN`, a clear of bulk `OUT`, then a recovery outcome.
fn assert_recovery_in_order(steps: usize, next: Action) {
    match steps {
        0 => assert!(
            matches!(next, Action::BulkOnlyMassStorageReset),
            "the class reset first"
        ),
        1 => assert!(
            matches!(
                next,
                Action::ClearHalt {
                    direction: Direction::DeviceToHost
                }
            ),
            "bulk IN second"
        ),
        2 => assert!(
            matches!(
                next,
                Action::ClearHalt {
                    direction: Direction::HostToDevice
                }
            ),
            "bulk OUT third"
        ),
        _ => assert!(
            matches!(
                next,
                Action::Done(
                    TransactionOutcome::Recovered { .. }
                        | TransactionOutcome::PortResetNeeded { .. }
                )
            ),
            "then a recovery outcome"
        ),
    }
}
