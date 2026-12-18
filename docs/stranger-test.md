# The stranger cadence

The release's whole claim is that a stranger, given this repository and nothing else, can build
the crate and run its proofs from the README alone. A real agent runs that check on a
cadence, and the weekly `stranger cadence` job fails when the
last run is past 28 days.

What a run is:

1. Clone the repository fresh.
2. Follow the README and nothing else: build, test, and run the proofs.
   The README must name the build and test commands (with any feature a test target needs), the
   bare-metal build with `rustup target add`, the Kani install before the first `cargo kani`, how
   long the proofs take and how to run one harness, what a passing run prints that looks alarming,
   how to run and revert one falsification patch, and how to check the minimum Rust version.
   Each one it lacks is a finding.
3. Note every place the README lied, omitted, or assumed. Those are findings against the README,
   not against the stranger.
4. Record the date on the line below.

Last run: 2026-12-18

Result of that run: the stranger read `main` at `c2656f8`, version `0.2.0`. It reached a passing
build, the tests, the documentation, the bare-metal builds, the minimum Rust version, all 92 Kani
proofs in 87 minutes on a shared host, one falsification patch and all five fuzz targets, and wrote
a program of its own that uses every class module. It found no failure in the crate and three gaps
in the README, and [the run's record](stranger-test-run-2026-12-18.md) gives each one with its fix
and the claim that held. Earlier runs: [2026-12-10](stranger-test-run-2026-12-10.md),
[2026-12-08](stranger-test-run-2026-12-08.md), which read the whole crate before the tag
`v0.1.0-pre.3`, and [2026-12-01](stranger-test-run-2026-12-01.md), which came before most of the
crate existed.
