//! Tests of the seam between the two plan types: one function drives either.
//!
//! The `tests` module holds the plan's own tests against each family. This file holds what is
//! neither family's own: the loop a host with both speeds writes over its own enum of the two plan
//! types, the two change-bit tables the plan reads through [`PortStatusLayout`], the hooks and the
//! port that reach a caller only through a trait, and the clear walk that sheds one change bit per
//! advance. `tests.rs` stands at the 2,000-line cap, so these tests are a file of their own,
//! declared beside `mod tests`.

use core::num::NonZeroU8;

use super::port::*;
use super::*;

/// The status reads a USB 2.0 port gives when a full-speed keyboard is plugged into a powered
/// port: connected and powered with the connection change set, then the change cleared, the reset
/// still running, and the reset ended with the port enabled. These are the replies `FakePort`
/// gives a `HighSpeedPortConnection` on port 3.
static MIXED_SPEED_USB2_REPLIES: [[u8; 4]; 4] = [
    [0x01, 0x01, 0x01, 0x00],
    [0x01, 0x01, 0x00, 0x00],
    [0x11, 0x01, 0x00, 0x00],
    [0x03, 0x01, 0x10, 0x00],
];

/// The status reads a USB 3 port gives when a device holds still on a link in U3: the connection
/// change, then the warm reset ended and the link retrained, then the hot reset ended with the
/// port enabled. These are the replies `FakeSuperSpeedPort` gives a `SuperSpeedPortConnection` on
/// port 1.
static MIXED_SPEED_USB3_REPLIES: [[u8; 4]; 3] = [
    [0x61, 0x02, 0x01, 0x00],
    [0x03, 0x02, 0x20, 0x00],
    [0x03, 0x02, 0x10, 0x00],
];

/// **One function drives a plan of either speed**, through a caller's own enum over the two plan
/// types and the one loop of the specification, and each run ends enabled at its own speed. The
/// crate publishes neither the enum nor the loop: a host that holds a port of each speed keeps the
/// fact here, where it chose the constructor.
#[test]
fn a_mixed_speed_hub_drives_both_plans_through_one_function() {
    enum AnyPlan {
        HighSpeed(HighSpeedPortConnection),
        SuperSpeed(SuperSpeedPortConnection),
    }

    enum Ended {
        Enabled(Speed),
        Empty,
        Change,
    }

    fn drive(
        mut plan: AnyPlan,
        reply: &mut dyn FnMut(&AnyPlan) -> &'static [u8],
    ) -> Result<Ended, PortConnectionError> {
        loop {
            plan = match plan {
                AnyPlan::HighSpeed(p) => {
                    let bytes = reply(&AnyPlan::HighSpeed(p));
                    match p.advance(bytes)? {
                        HighSpeedPortProgress::Continue(next) => AnyPlan::HighSpeed(next),
                        HighSpeedPortProgress::Enabled { speed } => {
                            return Ok(Ended::Enabled(speed));
                        }
                        HighSpeedPortProgress::Empty => return Ok(Ended::Empty),
                        HighSpeedPortProgress::OtherChange(_) => return Ok(Ended::Change),
                    }
                }
                AnyPlan::SuperSpeed(p) => {
                    let bytes = reply(&AnyPlan::SuperSpeed(p));
                    match p.advance(bytes)? {
                        SuperSpeedPortProgress::Continue(next) => AnyPlan::SuperSpeed(next),
                        SuperSpeedPortProgress::Enabled { speed } => {
                            return Ok(Ended::Enabled(speed));
                        }
                        SuperSpeedPortProgress::Empty => return Ok(Ended::Empty),
                        SuperSpeedPortProgress::OtherChange(_) => return Ok(Ended::Change),
                    }
                }
            };
        }
    }

    let mut usb2 = MIXED_SPEED_USB2_REPLIES.iter();
    let mut usb3 = MIXED_SPEED_USB3_REPLIES.iter();
    let mut reply = |plan: &AnyPlan| -> &'static [u8] {
        let (action, script) = match plan {
            AnyPlan::HighSpeed(p) => (p.action(), &mut usb2),
            AnyPlan::SuperSpeed(p) => (p.action(), &mut usb3),
        };
        match action {
            PortAction::Request(packet) if packet.request == GET_STATUS => {
                script.next().map_or(&[][..], |reply| &reply[..])
            }
            PortAction::Request(_) | PortAction::Wait { .. } => &[],
        }
    };

    assert!(matches!(
        drive(
            AnyPlan::HighSpeed(HighSpeedPortConnection::new(NonZeroU8::new(3).unwrap())),
            &mut reply
        ),
        Ok(Ended::Enabled(Speed::Full))
    ));
    assert!(matches!(
        drive(
            AnyPlan::SuperSpeed(SuperSpeedPortConnection::new(NonZeroU8::new(1).unwrap())),
            &mut reply
        ),
        Ok(Ended::Enabled(Speed::Super))
    ));
}

/// Each layout's `CHANGE_MASK` is the bitwise or of its own change enum, so a mask that disagrees
/// with the changes the layout reads fails here rather than proving less quietly.
#[test]
fn each_layout_change_mask_is_its_families_defined_changes() {
    let high_speed = PortChange::DEFINED
        .iter()
        .fold(0u16, |mask, change| mask | change.bit());
    assert_eq!(HighSpeedPort::CHANGE_MASK, high_speed);
    let super_speed = SuperSpeedPortChange::DEFINED
        .iter()
        .fold(0u16, |mask, change| mask | change.bit());
    assert_eq!(SuperSpeedPort::CHANGE_MASK, super_speed);
}

/// The two change bits the plan numbers itself are the bits both families give them, so the
/// shared constants cannot drift from either change enum.
#[test]
fn each_shared_change_bit_is_the_bit_its_family_names() {
    assert_eq!(CONNECTION_CHANGE, PortChange::Connection.bit());
    assert_eq!(CONNECTION_CHANGE, SuperSpeedPortChange::Connection.bit());
    assert_eq!(RESET_CHANGE, PortChange::Reset.bit());
    assert_eq!(RESET_CHANGE, SuperSpeedPortChange::Reset.bit());
}

/// **Only a USB 3 port has a warm reset.** A USB 2.0 port takes the two trait defaults and answers
/// `false` to both, whatever its words say; the USB 3 port answers from its own change word and
/// link state, so the two hooks are one layout's answer and not a constant of the trait.
#[test]
fn only_the_super_speed_layout_reports_a_warm_reset() {
    let high_speed = HighSpeedPort::parse(&[0x01, 0x01, 0x01, 0x00]).unwrap();
    assert!(!high_speed.has_warm_reset_change());
    assert!(!high_speed.requires_warm_reset());
    let warmed = SuperSpeedPort::parse(&[0x03, 0x02, 0x20, 0x00]).unwrap();
    assert!(warmed.has_warm_reset_change());
    let quiet = SuperSpeedPort::parse(&[0x03, 0x02, 0x00, 0x00]).unwrap();
    assert!(!quiet.has_warm_reset_change());
    let in_u3 = SuperSpeedPort::parse(&[0x61, 0x02, 0x00, 0x00]).unwrap();
    assert!(in_u3.requires_warm_reset());
}

/// **The power step reads the layout's own power bit**, bit 9 on a USB 3 port, so an unpowered USB
/// 3 port is refused before any reset and a powered one passes.
#[test]
fn a_super_speed_plan_reads_the_power_bit_at_bit_9() {
    let unpowered = SuperSpeedPort::parse(&[0x03, 0x00, 0x00, 0x00]).unwrap();
    let powered = SuperSpeedPort::parse(&[0x03, 0x02, 0x00, 0x00]).unwrap();
    assert!(!PortStatusLayout::is_powered(unpowered));
    assert!(PortStatusLayout::is_powered(powered));
    assert_eq!(
        <SuperSpeedPortConnection as PortPlan>::power(unpowered),
        Err(PortConnectionError::NotPowered)
    );
    assert_eq!(
        <SuperSpeedPortConnection as PortPlan>::power(powered),
        Ok(())
    );
}

/// **Each plan names the port it was built for**, read through the trait a host that holds both
/// speeds reaches it by: neither plan answers a constant, and the port is the one the constructor
/// was given.
#[test]
fn each_plan_names_the_port_it_was_built_for() {
    fn port_of<P: PortPlan>(plan: &P) -> NonZeroU8 {
        plan.port()
    }

    for number in [2u8, 3, 7] {
        let port = NonZeroU8::new(number).unwrap();
        assert_eq!(port_of(&HighSpeedPortConnection::new(port)), port);
        assert_eq!(
            port_of(&HighSpeedPortConnection::after_status_change(port)),
            port
        );
        assert_eq!(port_of(&SuperSpeedPortConnection::new(port)), port);
        assert_eq!(
            port_of(&SuperSpeedPortConnection::after_status_change(port)),
            port
        );
    }
}

/// **The clear walk sheds one change bit per advance and then decides.** The input here holds one
/// change bit, so one clear request drains it, and the advance after that, one step past what the
/// input can hold, decides rather than asking for another clear. A walk that failed to shrink the
/// pending set asks for the same clear until the runner gives up, which is why `step` asserts the
/// shrink in a debug build.
#[test]
fn the_clear_walk_sheds_its_one_bit_and_then_decides() {
    let one = NonZeroU8::new(1).unwrap();
    let reset_status = [0x03, 0x01, 0x10, 0x00];

    let plan = HighSpeedPortConnection::after_status_change(one);
    let HighSpeedPortProgress::Continue(plan) = plan.advance(&reset_status).unwrap() else {
        panic!("C_PORT_RESET alone opens the clear walk");
    };
    assert_eq!(
        plan.action(),
        PortAction::Request(clear_port_change(one, PortChange::Reset))
    );
    assert_eq!(
        plan.advance(&[]).unwrap(),
        HighSpeedPortProgress::OtherChange(HighSpeedPort::parse(&reset_status).unwrap())
    );

    let warm_status = [0x03, 0x02, 0x20, 0x00];

    let plan = SuperSpeedPortConnection::after_status_change(one);
    let SuperSpeedPortProgress::Continue(plan) = plan.advance(&warm_status).unwrap() else {
        panic!("C_BH_PORT_RESET alone opens the clear walk");
    };
    assert_eq!(
        plan.action(),
        PortAction::Request(<SuperSpeedPort as PortStatusLayout>::clear_request(
            one, 0x20
        ))
    );
    assert_eq!(
        plan.advance(&[]).unwrap(),
        SuperSpeedPortProgress::OtherChange(SuperSpeedPort::parse(&warm_status).unwrap())
    );
}
