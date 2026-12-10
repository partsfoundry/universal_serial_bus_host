# Stranger run, 2026-12-10

The third run of the stranger test for this Universal Serial Bus (USB) crate. It read the crate as
it stands after the tag `v0.1.0-pre.3`, with every class module, the real-device fixtures and their
test. This page records what the stranger did, what it found, and what the README and rustdoc say
as a result.

## How it was run

- A fresh agent session, model Opus, with no earlier context. Its instructions confined it to the
  README, the rustdoc output, `docs/stranger-test.md` for the protocol, and compiler messages, and
  told it not to read the crate's source to learn how it works.
- It cloned `main` at `88c96aa`, version `0.1.0-pre.3`, into an empty directory. It left the
  tracked files unchanged, apart from the one falsification patch, which it reverted.
- Toolchains: stable 1.100.1, the minimum version 1.85.1, nightly 2026-12-09, Kani 0.68.0 with the C Bounded Model Checker (CBMC)
  6.11.0, cargo-fuzz 0.13.2, on a Linux `x86_64` host. The Kani, cargo-fuzz and bare-metal target
  installs were already present, so their first-time install was not timed.
- Task text, in short: build, test, document, build for the three bare-metal targets and check the
  minimum Rust version; install Kani and run the proofs, one harness and one falsification patch;
  run each fuzz target for 60 seconds; write a program of its own, outside the clone, that depends
  on the crate by path and uses every class module through the public interface.

## Result

| Measure | Outcome |
|---|---|
| Build | passed, 1.0 seconds |
| Tests | passed: 241 unit tests, 9 real-device tests and 157 documentation tests |
| Documentation | `cargo doc --no-deps` passed with no warnings, also with private items and warnings denied |
| Bare-metal builds | passed for the three targets, about 1 second each; a target that was not installed stopped with `can't find crate for core`, as the README says |
| Minimum Rust version | 1.85.1 tested and built, including the bare-metal build |
| Kani setup | `cargo kani setup` in 5.8 seconds |
| One harness | `the_header_parsers_are_total`, 5.8 seconds, `VERIFICATION:- SUCCESSFUL` |
| One falsification patch | applied, failed with 18 index-out-of-bounds checks, reverted clean |
| Proofs | passed: 36 of 36 harnesses in 36 minutes 18 seconds under an 8 gigabyte cap; the slowest took 265, 223 and 184 seconds. Peak memory was not measured |
| Fuzzing | all three targets for 60 seconds each, no crash |
| Its own program | built with no warnings and ran: enumeration with strings, the configuration walk, and the boot keyboard, boot mouse, hub, mass storage, human interface device and communications device modules |
| README programs | all three, run against the README's git dependency pinned to a commit, exit 0 |

The crate worked at every step and no command failed because of it.

## Findings, and what changed

| # | Finding | Change |
|---|---|---|
| 1 | The README said a passing `cargo test` prints `test result: ok` twice. It prints it three times: the integration test `tests/real_devices.rs` has its own. | The README names all three. |
| 2 | No command built the documentation. | The build block has `cargo doc --no-deps --open`. |
| 3 | A stranger may look for `cargo run --example` in a repository with no `examples/` directory. | The README says the programs are documentation tests that print nothing and exit 0. The heading stays `EXAMPLES` in capitals, because the shared template's standalone check requires that exact heading. |
| 4 | Fuzzing gave a run command for one of three targets. | The README names `cargo +nightly fuzz list` and says the first run compiles for about 20 seconds from an empty corpus. |
| 5 | The README's `patch` command differed from the one in `docs/running-the-proofs.md`. | Both use `--no-backup-if-mismatch`. |
| 6 | `docs/class-module-proofs.md` said the README lists the chapter 9 proofs. It links to `docs/chapter-9-proofs.md`. | The page links there. |
| 7 | `docs/running-the-proofs.md` said the unreachable-code checks appear in each harness. Three harnesses have none. | It says most harnesses. |
| 8 | The rustdoc of `boot_mouse::BootReport` said only `parse` builds one, and the type implements `Default`. | The doc says `parse` builds one from a device's bytes and `default()` is no buttons and no movement. The `Default` stays. |
| 9 | The Fuzzing section said the crates.io package leaves out `fuzz/`, while the crate is not on crates.io. | It says the published package will leave it out. |

The stranger also confirmed the README's `can't find crate for core` claim, found every README link
and badge valid, and wrote a working program for every class module from the rustdoc alone.
