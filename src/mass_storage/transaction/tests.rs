//! Unit tests of the bulk-only transaction: each path of figures 1 and 2, reset recovery, and the
//! three wire tolerances.

use super::super::LogicalUnit;
use super::*;

/// The tag every test command carries.
const TAG: u32 = 0x0102_0304;

/// A control request or wrapper send that went through.
const NO_DATA: Completion<'static> = Completion::Transferred { length_bytes: 0 };

/// The wrapper send that went through.
const WRAPPER_SENT: Completion<'static> = Completion::Transferred { length_bytes: 31 };

/// A transaction for a command with a data stage of `bytes` bytes in `direction`.
fn transaction(
    direction: Direction,
    bytes: u32,
    tolerances: WireTolerances,
) -> BulkOnlyTransaction {
    let Ok(wrapper) = CommandBlockWrapper::new(TAG, bytes, direction, LogicalUnit::FIRST, &[0; 10])
    else {
        panic!("a ten-byte block is always accepted")
    };
    BulkOnlyTransaction::new(wrapper, tolerances)
}

/// A READ (10) of 512 bytes, with no tolerance.
fn read() -> BulkOnlyTransaction {
    transaction(Direction::DeviceToHost, 512, WireTolerances::default())
}

/// A 13-byte status with signature `signature`, tag `tag`, residue `residue` and status
/// `status`.
fn status_with(signature: u32, tag: u32, residue: u32, status: u8) -> [u8; 13] {
    let mut bytes = [0u8; 13];
    bytes[0..4].copy_from_slice(&signature.to_le_bytes());
    bytes[4..8].copy_from_slice(&tag.to_le_bytes());
    bytes[8..12].copy_from_slice(&residue.to_le_bytes());
    bytes[12] = status;
    bytes
}

/// A valid status for the test command.
fn status(residue: u32, status: u8) -> [u8; 13] {
    status_with(COMMAND_STATUS_WRAPPER_SIGNATURE, TAG, residue, status)
}

/// Drive a transaction already past its status into reset recovery, answering each of the three
/// steps with `steps`, and return the outcome.
fn recover(transaction: &mut BulkOnlyTransaction, steps: [Completion<'_>; 3]) -> Action {
    assert_eq!(transaction.action(), Action::BulkOnlyMassStorageReset);
    let bulk_in = transaction.complete(steps[0]);
    assert_eq!(
        bulk_in,
        Action::ClearHalt {
            direction: Direction::DeviceToHost
        }
    );
    let bulk_out = transaction.complete(steps[1]);
    assert_eq!(
        bulk_out,
        Action::ClearHalt {
            direction: Direction::HostToDevice
        }
    );
    transaction.complete(steps[2])
}

/// Reset recovery whose three steps all succeed, ending in `Recovered` for `reason`.
fn assert_recovered(transaction: &mut BulkOnlyTransaction, reason: ResetReason) {
    let done = recover(transaction, [NO_DATA; 3]);
    assert_eq!(done, Action::Done(TransactionOutcome::Recovered { reason }));
}

/// **A command with no data stage goes from the wrapper straight to the status** (figure 1, case
/// 1 of section 6.7).
#[test]
fn a_command_without_data_reads_the_status_after_the_wrapper() {
    let mut t = transaction(Direction::HostToDevice, 0, WireTolerances::default());
    let Action::SendCommandBlockWrapper { bytes } = t.action() else {
        panic!("the wrapper comes first")
    };
    assert_eq!(&bytes[0..4], b"USBC");
    assert_eq!(t.complete(WRAPPER_SENT), Action::ReadCommandStatusWrapper);
    let reply = status(0, 0);
    let done = t.complete(Completion::Received { reply: &reply });
    assert_eq!(
        done,
        Action::Done(TransactionOutcome::Passed { residue_bytes: 0 })
    );
}

/// **A read moves its data on bulk `IN` and passes with the device's residue** (case 6, and case 5
/// for a short read).
#[test]
fn a_read_passes_with_the_residue_the_device_reports() {
    let mut t = read();
    let data = t.complete(WRAPPER_SENT);
    assert_eq!(
        data,
        Action::TransferData {
            direction: Direction::DeviceToHost,
            length_bytes: 512
        }
    );
    let after = t.complete(Completion::Transferred { length_bytes: 500 });
    assert_eq!(after, Action::ReadCommandStatusWrapper);
    let reply = status(12, 0);
    let done = t.complete(Completion::Received { reply: &reply });
    assert_eq!(
        done,
        Action::Done(TransactionOutcome::Passed { residue_bytes: 12 })
    );
}

/// **A write moves its data on bulk `OUT`, and a failed status ends the transaction for the caller
/// to read sense** (case 12, then section 6.6.4).
#[test]
fn a_write_that_fails_ends_in_failed_for_the_caller_to_read_sense() {
    let mut t = transaction(Direction::HostToDevice, 4096, WireTolerances::default());
    let data = t.complete(WRAPPER_SENT);
    assert_eq!(
        data,
        Action::TransferData {
            direction: Direction::HostToDevice,
            length_bytes: 4096
        }
    );
    t.complete(Completion::Transferred { length_bytes: 4096 });
    let reply = status(0, 1);
    let done = t.complete(Completion::Received { reply: &reply });
    assert_eq!(
        done,
        Action::Done(TransactionOutcome::Failed { residue_bytes: 0 })
    );
}

/// **A wrapper send that stalls, fails, moves the wrong count or is answered with a status runs
/// reset recovery** (section 5.3.1).
#[test]
fn a_wrapper_not_sent_runs_reset_recovery() {
    let reply = status(0, 0);
    for completion in [
        Completion::Stalled,
        Completion::Failed,
        Completion::Transferred { length_bytes: 30 },
        Completion::Transferred { length_bytes: 32 },
        Completion::Received { reply: &reply },
    ] {
        let mut t = read();
        assert_eq!(t.complete(completion), Action::BulkOnlyMassStorageReset);
        assert_recovered(&mut t, ResetReason::WrapperNotSent);
    }
}

/// **A stalled data stage clears that endpoint's halt and goes on to the status** (section 5.3.2
/// and figure 1), for both directions.
#[test]
fn a_stalled_data_stage_clears_its_endpoint_and_reads_the_status() {
    for direction in [Direction::DeviceToHost, Direction::HostToDevice] {
        let mut t = transaction(direction, 512, WireTolerances::default());
        t.complete(WRAPPER_SENT);
        assert_eq!(
            t.complete(Completion::Stalled),
            Action::ClearHalt { direction }
        );
        assert_eq!(t.complete(NO_DATA), Action::ReadCommandStatusWrapper);
        let reply = status(512, 1);
        let done = t.complete(Completion::Received { reply: &reply });
        assert_eq!(
            done,
            Action::Done(TransactionOutcome::Failed { residue_bytes: 512 })
        );
    }
}

/// **A clear of a stalled data endpoint that does not succeed runs reset recovery.**
#[test]
fn a_data_stall_not_cleared_runs_reset_recovery() {
    let reply = status(0, 0);
    for completion in [
        Completion::Stalled,
        Completion::Failed,
        Completion::Transferred { length_bytes: 1 },
        Completion::Received { reply: &reply },
    ] {
        let mut t = read();
        t.complete(WRAPPER_SENT);
        t.complete(Completion::Stalled);
        assert_eq!(t.complete(completion), Action::BulkOnlyMassStorageReset);
        assert_recovered(&mut t, ResetReason::DataStallNotCleared);
    }
}

/// **A data stage that fails other than by a stall, or reports more than was asked for, runs reset
/// recovery.**
#[test]
fn a_failed_data_stage_runs_reset_recovery() {
    let reply = status(0, 0);
    for completion in [
        Completion::Failed,
        Completion::Transferred { length_bytes: 513 },
        Completion::Received { reply: &reply },
    ] {
        let mut t = read();
        t.complete(WRAPPER_SENT);
        assert_eq!(t.complete(completion), Action::BulkOnlyMassStorageReset);
        assert_recovered(&mut t, ResetReason::DataStageFailed);
    }
}

/// **A status read that stalls or fails clears bulk `IN` and reads again** (figure 2).
#[test]
fn a_status_read_that_fails_once_clears_bulk_in_and_retries() {
    for first in [
        Completion::Stalled,
        Completion::Failed,
        Completion::Transferred { length_bytes: 13 },
    ] {
        let mut t = transaction(Direction::HostToDevice, 0, WireTolerances::default());
        t.complete(WRAPPER_SENT);
        let clear = t.complete(first);
        assert_eq!(
            clear,
            Action::ClearHalt {
                direction: Direction::DeviceToHost
            }
        );
        assert_eq!(t.complete(NO_DATA), Action::ReadCommandStatusWrapper);
        let reply = status(0, 0);
        let done = t.complete(Completion::Received { reply: &reply });
        assert_eq!(
            done,
            Action::Done(TransactionOutcome::Passed { residue_bytes: 0 })
        );
    }
}

/// **A second failed status read runs reset recovery** (figure 2).
#[test]
fn a_status_read_that_fails_twice_runs_reset_recovery() {
    let mut t = read();
    t.complete(WRAPPER_SENT);
    t.complete(Completion::Transferred { length_bytes: 512 });
    t.complete(Completion::Stalled);
    t.complete(NO_DATA);
    assert_eq!(
        t.complete(Completion::Stalled),
        Action::BulkOnlyMassStorageReset
    );
    assert_recovered(&mut t, ResetReason::StatusNotReceived);
}

/// **A clear of bulk `IN` after a failed status read that does not succeed runs reset recovery.**
#[test]
fn a_status_stall_not_cleared_runs_reset_recovery() {
    let mut t = read();
    t.complete(WRAPPER_SENT);
    t.complete(Completion::Transferred { length_bytes: 512 });
    t.complete(Completion::Failed);
    assert_eq!(
        t.complete(Completion::Stalled),
        Action::BulkOnlyMassStorageReset
    );
    assert_recovered(&mut t, ResetReason::StatusStallNotCleared);
}

/// **A phase error runs reset recovery** (section 5.3.3.1), on the first read and on the retry.
#[test]
fn a_phase_error_runs_reset_recovery() {
    let reply = status(0, 2);
    let mut first = read();
    first.complete(WRAPPER_SENT);
    first.complete(Completion::Transferred { length_bytes: 512 });
    let reset = first.complete(Completion::Received { reply: &reply });
    assert_eq!(reset, Action::BulkOnlyMassStorageReset);
    assert_recovered(&mut first, ResetReason::PhaseError);

    let mut retried = read();
    retried.complete(WRAPPER_SENT);
    retried.complete(Completion::Stalled);
    retried.complete(NO_DATA);
    let reset = retried.complete(Completion::Received { reply: &reply });
    assert_eq!(reset, Action::BulkOnlyMassStorageReset);
    assert_recovered(&mut retried, ResetReason::PhaseError);
}

/// **A status that is not valid or not meaningful runs reset recovery at once, without a retry**
/// (section 6.5), and names the rule it broke.
#[test]
fn an_invalid_status_runs_reset_recovery_without_a_retry() {
    let cases: [(&[u8], CommandStatusError); 5] = [
        (
            &status(0, 0)[..12],
            CommandStatusError::WrongLength {
                received_length_bytes: 12,
            },
        ),
        (
            &status_with(super::super::COMMAND_BLOCK_WRAPPER_SIGNATURE, TAG, 0, 0),
            CommandStatusError::WrongSignature {
                signature: super::super::COMMAND_BLOCK_WRAPPER_SIGNATURE,
            },
        ),
        (
            &status_with(COMMAND_STATUS_WRAPPER_SIGNATURE, TAG + 1, 0, 0),
            CommandStatusError::WrongTag {
                expected: TAG,
                received: TAG + 1,
            },
        ),
        (
            &status(0, 3),
            CommandStatusError::UndefinedStatus { status: 3 },
        ),
        (
            &status(513, 0),
            CommandStatusError::ResidueTooLarge {
                status: 0,
                residue_bytes: 513,
                data_transfer_length_bytes: 512,
            },
        ),
    ];
    for (reply, error) in cases {
        let mut t = read();
        t.complete(WRAPPER_SENT);
        t.complete(Completion::Transferred { length_bytes: 512 });
        let reset = t.complete(Completion::Received { reply });
        assert_eq!(reset, Action::BulkOnlyMassStorageReset);
        assert_recovered(&mut t, ResetReason::InvalidStatus { error });
    }
}

/// **A step of reset recovery that stalls or fails does not stop the others, and ends the
/// transaction in a port reset** (section 5.3.4).
#[test]
fn a_reset_step_that_fails_still_runs_the_rest_and_asks_for_a_port_reset() {
    let reply = status(0, 0);
    let bad = [
        Completion::Stalled,
        Completion::Failed,
        Completion::Transferred { length_bytes: 8 },
        Completion::Received { reply: &reply },
    ];
    for failing_step in 0..3 {
        for completion in bad {
            let mut t = read();
            t.complete(Completion::Failed);
            let mut steps = [NO_DATA; 3];
            steps[failing_step] = completion;
            let done = recover(&mut t, steps);
            let outcome = TransactionOutcome::PortResetNeeded {
                reason: ResetReason::WrapperNotSent,
            };
            assert_eq!(done, Action::Done(outcome));
        }
    }
}

/// **Once over, the transaction ignores every completion and keeps answering `Done`.**
#[test]
fn a_finished_transaction_stays_done() {
    let mut t = transaction(Direction::HostToDevice, 0, WireTolerances::default());
    t.complete(WRAPPER_SENT);
    let reply = status(0, 0);
    let done = t.complete(Completion::Received { reply: &reply });
    for completion in [NO_DATA, Completion::Stalled, Completion::Failed] {
        assert_eq!(t.complete(completion), done);
        assert_eq!(t.action(), done);
    }
}

/// **The longest path asks for exactly `MAXIMUM_TRANSACTION_ACTIONS` actions before `Done`**: a
/// stalled data stage, a failed status read, a failed retry, and reset recovery.
#[test]
fn the_longest_path_takes_the_maximum_actions() {
    let mut t = read();
    let mut actions = 1;
    for completion in [
        WRAPPER_SENT,
        Completion::Stalled,
        NO_DATA,
        Completion::Failed,
        NO_DATA,
        Completion::Failed,
        NO_DATA,
        NO_DATA,
    ] {
        assert!(!matches!(t.complete(completion), Action::Done(_)));
        actions += 1;
    }
    assert_eq!(actions, MAXIMUM_TRANSACTION_ACTIONS);
    let done = t.complete(NO_DATA);
    let outcome = TransactionOutcome::Recovered {
        reason: ResetReason::StatusNotReceived,
    };
    assert_eq!(done, Action::Done(outcome));
}

/// **The alternate signature `USBU` is taken only when the caller allows it, and no other wrong
/// signature is.**
#[test]
fn the_alternate_signature_is_taken_only_when_allowed() {
    let alternate = status_with(0x5542_5355, TAG, 0, 0);
    let other = status_with(0x5642_5355, TAG, 0, 0);
    let tolerances = WireTolerances {
        accept_alternate_status_signature: true,
        ..WireTolerances::default()
    };
    for (tolerances, reply, passes) in [
        (WireTolerances::default(), alternate, false),
        (tolerances, alternate, true),
        (tolerances, other, false),
    ] {
        let mut t = transaction(Direction::HostToDevice, 0, tolerances);
        t.complete(WRAPPER_SENT);
        let after = t.complete(Completion::Received { reply: &reply });
        let passed = Action::Done(TransactionOutcome::Passed { residue_bytes: 0 });
        assert_eq!(after == passed, passes);
    }
}

/// **A wrong tag is taken only when the caller allows it.**
#[test]
fn a_wrong_tag_is_taken_only_when_allowed() {
    let reply = status_with(COMMAND_STATUS_WRAPPER_SIGNATURE, 0xdead_beef, 0, 0);
    let tolerances = WireTolerances {
        accept_wrong_status_tag: true,
        ..WireTolerances::default()
    };
    for (tolerances, passes) in [(WireTolerances::default(), false), (tolerances, true)] {
        let mut t = transaction(Direction::HostToDevice, 0, tolerances);
        t.complete(WRAPPER_SENT);
        let after = t.complete(Completion::Received { reply: &reply });
        let passed = Action::Done(TransactionOutcome::Passed { residue_bytes: 0 });
        assert_eq!(after == passed, passes);
    }
}

/// **With the residue ignored, the residue is what the data stage did not move**: the shortfall
/// of a short transfer, or the whole length after a stall. A residue past the length is no
/// longer refused, since it is never read.
#[test]
fn an_ignored_residue_is_what_the_data_stage_did_not_move() {
    let tolerances = WireTolerances {
        ignore_residue: true,
        ..WireTolerances::default()
    };
    let reply = status(u32::MAX, 0);

    let mut short = transaction(Direction::DeviceToHost, 512, tolerances);
    short.complete(WRAPPER_SENT);
    short.complete(Completion::Transferred { length_bytes: 100 });
    let done = short.complete(Completion::Received { reply: &reply });
    assert_eq!(
        done,
        Action::Done(TransactionOutcome::Passed { residue_bytes: 412 })
    );

    let mut stalled = transaction(Direction::DeviceToHost, 512, tolerances);
    stalled.complete(WRAPPER_SENT);
    stalled.complete(Completion::Stalled);
    stalled.complete(NO_DATA);
    let done = stalled.complete(Completion::Received { reply: &reply });
    assert_eq!(
        done,
        Action::Done(TransactionOutcome::Passed { residue_bytes: 512 })
    );
}

/// **The tolerances never rescue a reply of the wrong length or an undefined status.**
#[test]
fn the_tolerances_do_not_rescue_a_wrong_length_or_an_undefined_status() {
    let every = WireTolerances {
        accept_alternate_status_signature: true,
        accept_wrong_status_tag: true,
        ignore_residue: true,
    };
    let long = [0u8; 14];
    let undefined = status(0, 7);
    for (reply, error) in [
        (
            &long[..],
            CommandStatusError::WrongLength {
                received_length_bytes: 14,
            },
        ),
        (
            &undefined[..],
            CommandStatusError::UndefinedStatus { status: 7 },
        ),
    ] {
        let mut t = transaction(Direction::HostToDevice, 0, every);
        t.complete(WRAPPER_SENT);
        t.complete(Completion::Received { reply });
        assert_recovered(&mut t, ResetReason::InvalidStatus { error });
    }
}
