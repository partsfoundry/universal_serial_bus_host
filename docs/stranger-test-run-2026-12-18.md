# Stranger run, 2026-12-18

The fourth run of the stranger test for this Universal Serial Bus (USB) crate. It read the crate as
it stands at version `0.2.0` (`c2656f8`), with the audio, Ethernet and vendor serial modules and the
real-device fixtures. This page records what the stranger did, what it found, and what the README
and rustdoc say as a result.

## How it was run

- A fresh agent session, model DeepSeek V4.1 Flash, with no earlier context. Its instructions
  confined it to the README, the rustdoc output, `docs/stranger-test.md` for the protocol, and
  compiler messages, and told it not to read the crate's source to learn the interface.
- It cloned `main` at `c2656f8`, version `0.2.0`, into an empty directory on `anvil`, a Linux
  `x86_64` host with 80 cores. Another Kani job shared the host during the proofs. It left the
  tracked files unchanged, apart from the one falsification patch, which it reverted; the clone's
  `git status --porcelain` was empty at the end.
- Toolchains: stable Rust 1.100.1, nightly, Kani 0.68.0 with the C Bounded Model Checker (CBMC)
  6.11.0, cargo-fuzz 0.13.2, and the minimum Rust version 1.85.
- Task text, in short: build, test, document, build for the three bare-metal targets and check the
  minimum Rust version; install Kani and run the proofs, one harness and one falsification patch;
  run each fuzz target for 60 seconds; write a program of its own, outside the clone, that depends
  on the crate by path and uses every class module through the public interface.

## Result

| Measure | Outcome |
|---|---|
| Build | passed, 2.63 seconds |
| Tests | passed in 10.16 seconds: 448 unit tests, 2 in `tests/audio.rs`, 20 passed and 1 ignored in `tests/real_devices.rs`, and 245 documentation tests |
| Documentation | `cargo doc --no-deps` passed with no warnings, 1.29 seconds |
| Bare-metal builds | passed for the three targets, 2.3 to 2.8 seconds each |
| Minimum Rust version | `cargo +1.85 test` passed in 10.45 seconds; `cargo +1.84 test` failed with ``feature `edition2024` is required``, as the README says |
| Kani setup | `cargo kani setup` in 7.94 seconds |
| One harness | passed, 6.38 seconds |
| One falsification patch | applied, failed with index-out-of-bounds checks, reverted |
| Proofs | passed: 92 of 92 harnesses in 5,218.93 seconds (86 minutes 59 seconds) on the host shared with another Kani job, with a cgroup peak of 7,051,931,648 bytes (6.57 GiB) under an 8 gigabyte cap; the documented alarming warnings were present |
| Fuzzing | all five targets for 60 seconds each, with no crash and no artifacts; run counts 562,993, 6,786,174, 2,839,364, 555,240 and 7,532,801 (the first target included about 19 seconds of compilation) |
| Its own program | built outside the clone with no warnings and ran, printing `all class modules exercised`; it used `boot_keyboard`, `boot_mouse`, `hub`, `mass_storage`, `human_interface_device`, `communications_device`, `vendor_serial::{ftdi, cp210x, ch34x}`, `ethernet_device` (including `transfer_block_16_bit`), `audio`, `descriptor`, `request`, `device_state` and `enumeration` |
| README programs | all six, run as the doctests the listing names and compiled separately as standalone programs, exit 0 with no warnings and print nothing |

The crate worked at every step and no command failed because of it.

## Findings, and what changed

| # | Finding | Change |
|---|---|---|
| 1 | The README said a passing `cargo test` prints `test result: ok` three times. It prints it four times: for the unit tests, `tests/audio.rs`, `tests/real_devices.rs` and the documentation tests. One real-device test is ignored and waits for the adapter captures of issue #113. | The README says four, names `tests/audio.rs`, and says one real-device test is ignored and waits for the adapter captures of issue #113. |
| 2 | The Fuzzing section names five targets and `cargo +nightly fuzz list` lists five, while the README said `cargo +nightly fuzz list` names all four. | The README says five. |
| 3 | The proof time and memory sentence gave no measured distinction: it said 50 to 55 minutes and a peak near 4 gigabytes. | The README gives 50 to 55 minutes on an idle host and 87 minutes on a host shared with another Kani job, and the measured cgroup peak of 7,051,931,648 bytes (6.6 GiB) with an 8 gigabyte cap. |

Nothing else was found against the crate or the rustdoc.

## The claim that held

The stranger reported that the six README programs are not doctests. That report was wrong:
`src/lib.rs:3` is `#![doc = include_str!("../README.md")]`, and `cargo test --doc -- --list` names the
six README programs `src/lib.rs - (line 145)` through `(line 298)`, with the six line numbers `145`,
`176`, `205`, `237`, `265` and `298`. The claim that the programs are doctests held, and nothing
changed for it.
