//! Tests of the four questions [`Port`] answers for both port status layouts.
//!
//! [`HighSpeedPort`] and [`SuperSpeedPort`] each answer the four with a `const fn` of their own, so
//! a call through `&dyn Port` on either reaches that method and never the trait's default body. The
//! default body is what an implementor that supplies [`Port::status_word`] alone gets, so the test
//! below carries one such implementor and asks it the same four questions.
//!
//! Every status word here is a literal. A word assembled from the bit constants would move with a
//! wrong constant and give the same answers, which is how a wrong shift survived the tests in
//! `tests.rs`.

use super::*;

/// **A port whose only answer is the status word it holds**, which leaves the four questions to
/// the default body of [`Port`]. Nothing else in this crate takes that path, so this is the only
/// implementor that reaches the default body at all.
struct WordOnly(u16);

impl Port for WordOnly {
    fn status_word(&self) -> u16 {
        self.0
    }
}

/// **A `wPortStatus` word and the four answers it must give**, in the order connected, enabled,
/// over-current and resetting. The four shared bits are set one at a time, each alone, and the last
/// word holds bit 9 alone: low speed in one layout and port power in the other, legal in both and
/// clear of the four, so every question answers false.
const WORDS: [(u16, [bool; 4]); 5] = [
    (0x0001, [true, false, false, false]),
    (0x0002, [false, true, false, false]),
    (0x0008, [false, false, true, false]),
    (0x0010, [false, false, false, true]),
    (0x0200, [false, false, false, false]),
];

/// The four answers of `port`, in the order [`WORDS`] holds them.
fn answers(port: &dyn Port) -> [bool; 4] {
    [
        port.is_connected(),
        port.is_enabled(),
        port.is_over_current(),
        port.is_resetting(),
    ]
}

/// The four `GET_STATUS` reply bytes that carry `word` as `wPortStatus`.
fn reply(word: u16) -> [u8; 4] {
    let [low, high] = word.to_le_bytes();
    [low, high, 0, 0]
}

/// Each shared bit answers its own question and no other, on a port of either speed, through the
/// one trait object a host holds both in.
#[test]
fn each_shared_bit_answers_its_question_on_both_layouts() {
    for (word, expected) in WORDS {
        let high_speed = HighSpeedPort::parse(&reply(word)).unwrap();
        let super_speed = SuperSpeedPort::parse(&reply(word)).unwrap();
        assert_eq!(answers(&high_speed), expected, "{word:#06x} high speed");
        assert_eq!(answers(&super_speed), expected, "{word:#06x} super speed");
    }
}

/// With only the status word supplied, each of the four default bodies reads its own bit: the
/// answers follow the four bits and nothing else.
#[test]
fn a_port_that_supplies_only_its_status_word_gets_the_four_default_answers() {
    for (word, expected) in WORDS {
        let port = WordOnly(word);
        assert_eq!(answers(&port), expected, "{word:#06x}");
    }
}

/// Bit 4 alone means the port is being reset, and leaves the other three clear, which is the bit
/// the reset constant must hold.
#[test]
fn a_word_with_only_the_reset_bit_set_is_resetting() {
    let word = 0x0010;
    let high_speed = HighSpeedPort::parse(&reply(word)).unwrap();
    let super_speed = SuperSpeedPort::parse(&reply(word)).unwrap();
    let word_only = WordOnly(word);
    for port in [&high_speed as &dyn Port, &super_speed, &word_only] {
        assert!(port.is_resetting());
        assert!(!port.is_connected() && !port.is_enabled() && !port.is_over_current());
        assert_eq!(port.status_word(), word);
    }
}
