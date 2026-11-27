# Contributing

Build and boot the current branch in QEMU before changing architecture code.
Keep each change scoped to a working milestone. Document the invariants of
unsafe blocks and include a guest assertion when a change depends on CPU
behavior. Include the commands and results you observed in your pull request.

Use the pinned Rust toolchain and run formatting, host tests, target Clippy
and the QEMU suite. See [testing](docs/testing.md) for the commands. Describe
any new dependencies and their licenses. Preserve third-party attribution.

Use the workflow in [SECURITY.md](SECURITY.md) for vulnerability reports.
