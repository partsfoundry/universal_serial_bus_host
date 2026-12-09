# Stranger run, 2026-12-08

The second run of the stranger test for this Universal Serial Bus (USB) crate, over the whole crate:
enumeration, the hub, boot keyboard and mouse, mass storage, human interface devices and serial ports all arrived after the
first run. This page records what the stranger did, what it found, and what the README and rustdoc
say as a result.

## How it was run

- A fresh agent session, model Opus. Its instructions said that any project-instruction or memory
  text in its context concerned other projects and that it should ignore that text.
- Its working directory held a fresh clone of the pull request branch that added the README's
  comparison section, at `ea13da5`. Its instructions confined it to that directory and a scratch
  area for installers.
- The operator withheld the answer key by deleting `docs/stranger-test.md` and committing the
  deletion in the clone.
- It started with no Rust toolchain: its own `RUSTUP_HOME` and `CARGO_HOME`, with `rustup`
  installed by the official script, so every install step after that came from the README. Every
  Kani and fuzz command ran under `systemd-run --user --scope -p MemoryMax=8G`.
- Its guides were the README and the rustdoc, and it had to report as a finding every other file it
  read.
- Task text, in short: build, test, document, build for the three bare-metal targets and check the
  minimum Rust version; install Kani and run the proofs, one harness and one falsification patch;
  run each fuzz target for 30 seconds; write a program of its own that enumerates a canned device,
  walks one composite configuration with all six class finders, drives a bulk-only read, parses a
  human interface device report descriptor and decodes keyboard reports, and tries the refusals the
  docs suggest; then read the comparison section and the BUGS list as a person deciding whether to
  adopt the crate.

## Result

| Measure | Outcome |
|---|---|
| Build | passed, 1.4 seconds |
| Tests | passed: `test result: ok` for the unit tests and for the documentation tests, none failed or ignored |
| Documentation | `cargo doc --no-deps` passed with no warnings |
| Bare-metal builds | passed for `x86_64-unknown-none`, `aarch64-unknown-none-softfloat` and `riscv64imac-unknown-none-elf`; without `rustup target add` the first stopped with `can't find crate for core`, as the README says |
| Minimum Rust version | 1.85 tested and built; 1.84 stopped at the manifest with the quoted message |
| Kani install | `cargo install --locked kani-verifier --version 0.68.0` in 4.5 seconds, then `cargo kani setup` in 23 seconds |
| Proofs | passed: 36 of 36 harnesses in 36 minutes 3 seconds at a peak of 3.47 gigabytes; the slowest took 238, 232 and 209 seconds |
| One harness | `the_header_parsers_are_total`, 9 seconds |
| One falsification patch | applied, failed the harness with 63 index-out-of-bounds checks, reverted clean; it applied 147 lines off |
| Fuzzing | all three targets for 30 seconds each, no crash, no untracked files left behind |
| Its own program | built with no warnings and every step worked: enumeration at high speed with strings, all six finders on one 164-byte composite configuration, a hub bitmap and port status, a read through `BulkOnlyTransaction`, a report descriptor, key changes with evdev codes, serial line coding and state, and about 25 refusals, each naming its cause |
| Files read beyond README and rustdoc | `docs/running-the-proofs.md`, `Cargo.toml` and one falsification patch |
| Tools installed by the stranger | `rustup`, stable, 1.85, 1.84, the three targets, `kani-verifier`, `cargo-fuzz` and a nightly toolchain, all from the README's commands or the `rustup` script |

## Questions, from its write-up

1. How is a project meant to depend on the crate, which is not on crates.io?
2. Is a SuperSpeed device supported? `Speed::Super` exists.
3. What does the BUGS line about interface association descriptors mean? A device that carries one
   worked.
4. Does "no decoding of strings" mean only that enumeration does not decode them?
5. Which is true: a harness named `two_boot_keyboard_interfaces_are_matched_as_two`, or "no second
   keyboard"?
6. Which seven of the eighteen harnesses in `src/verification.rs` are not about chapter 9?
7. Does a successful finder mean the configuration is well formed?
8. Does CI check that the falsification patches still apply exactly?

## Findings, and what changed

| # | Finding | Change |
|---|---|---|
| 1 | No way to depend on the crate, which is not published. | A Using it section gives the git dependency and says the crate has no dependencies. |
| 2 | The README said 20 minutes and 3 gigabytes for the proofs; the run took 36 minutes and 3.47 gigabytes. | The README says 35 to 40 minutes and 3.5 gigabytes, and suggests an 8 gigabyte cap. |
| 3 | The Kani install, one harness and one patch were only in `docs/running-the-proofs.md`. | The README holds those commands inline. |
| 4 | The README did not say what a passing test run prints. | It says `test result: ok` prints twice. The template's check refuses a count of tests in a README, so it gives no counts. |
| 5 | Fuzzing needed a nightly toolchain with no install command. | The README gives `rustup toolchain install nightly --profile minimal`. |
| 6 | A C linker and, for fuzzing, a C++ compiler were assumed. | The README lists them. |
| 7 | `patch` was assumed. | The README lists it. |
| 8 | The falsification patches applied with line offsets, one of 147 lines. | All 36 are regenerated and apply with `patch --fuzz=0` and no offset. CI applies patches with `git apply`, which accepts an offset, so a patch can drift again without a red check. A strict check belongs in the shared workflow. |
| 9 | "No decoding of strings" was false of the crate: `StringDescriptor::decode_utf16` decodes one. | The README says enumeration decodes none and `decode_utf16` does. |
| 10 | The README listed interface association descriptors as a limit, which read as a refusal. | The README says they are passed over, not used to group interfaces. |
| 11 | A finder stopped at its match, so a defect past it went unseen. | BUGS says so and recommends walking the configuration once with `ConfigurationWalk`. |
| 12 | The README said nothing of SuperSpeed devices. | It says a USB 3 device enumerates with a 512-byte control packet and a USB 3 hub is refused. |
| 13 | `EnumeratedDevice` keeps no bytes, which only the rustdoc said. | The README says it. |
| 14 | The README named hub requests in specification spelling, and no function has that name. | It names the eleven functions. |
| 15 | The README listed 11 of the 18 harnesses in `src/verification.rs` and did not say where the other 7 were. | It says which are about chapter 9, the boot keyboard and the hub, and the chapter 9 list moves to `docs/chapter-9-proofs.md`. |
| 16 | BUGS said the crate reports no second keyboard, beside a proof named for two keyboard interfaces. | The proof covers the match moving from one interface to the next. BUGS says so. |
| 17 | The link to `docs/compared-crates.toml` returned 404 before the branch merged. | None needed: the file exists once the branch merges. |
| 18 | The crate had no dependencies, which the README left out. | The Using it section says so. |
| 19 | The comparison left out game controllers for `embassy-usb` and the `libusb` mode of `crab-usb`, and carried no date. | Both are in, and the section opens with the date it was read. |

The stranger found nothing wrong in the minimum Rust version text, the `unsafe` claim, the fuzzing
text, the ignored fuzz directories or the three README examples.

## Confident wrong answers

The stranger expected the proofs to take about 20 minutes, to add the crate from crates.io, to find
no string decoding, to find a device with an interface association descriptor out of scope, to find a
successful finder to mean a well-formed configuration, and to find hub functions named after the
specification's requests.

## Limits of this run

- The host already had a C compiler and a linker, so the run could not show what a missing one prints.
  The prerequisites in findings 6 and 7 follow from what the build needs.
- The stranger was a fresh session but not a separate process with a stripped configuration. Its
  instructions asked it to ignore outside instructions and files, and nothing enforced that.
- The operator is not the stranger. The operator wrote the fixes from the findings, and no later run
  has checked them.
- It did not check the claims "allocates nothing" and "agrees on 140 of 144 rows", and it did not
  test `PortConnection`, `WireTolerances` or `with_strings` on a device with no languages.
