# Testing

```sh
cargo fmt --all -- --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo clippy --locked -p brizna --target x86_64-unknown-none --release -- -D warnings
cargo clippy --locked -p brizna --target x86_64-unknown-none --release --features guest-test -- -D warnings
cargo xtask doctor
cargo xtask image
cargo xtask test
```

The test harness launches a fresh VM with two virtual CPUs by default, no NIC, a 45 s
deadline, read-only OVMF code, and a file-backed COM1 log. The default is
TCG with 192 MiB. Set `BRIZNA_ACCEL=kvm` when supported and
`BRIZNA_MEMORY` to select a different RAM size in MiB.

The integration test uses a separate `guest-test` kernel and the
`isa-debug-exit` device. Writes of 0x10 and 0x11 produce host statuses 33
and 35, respectively. The runner requires a single kernel start, all ordered
assertions, a completion record and status 33. Panic, timeout, or an
unexpected exit fails the test. The serial log is in
`target/brizna/guest-test/serial.log`.

`cargo xtask debug` launches the normal image halted at reset. Connect a
second terminal using:

```sh
gdb target/brizna/normal/brizna.elf
(gdb) target remote 127.0.0.1:1234
(gdb) hbreak _start
(gdb) continue
```

The normal ISO is independently checked with `cargo xtask smoke`. It must
run its Ring 3 startup sequence, show two real service faults and a new
PID in the same boot, reach idle, and remain running during a short host
observation. QEMU is then stopped by the harness. That log is saved in
`target/brizna/normal/serial.log`.

The guest-test kernel exports up to 384 trace records. The ring overwrites
the oldest records and reports the number discarded. Entries include
a sequence number, APIC tick, event, PID and bounded metadata. The
host validates record order and the recovery trace before accepting the
test. Run the trace reader with:

```sh
cargo xtask trace target/brizna/guest-test/serial.log
cargo xtask trace target/brizna/guest-test/serial.log --json
```

`cargo xtask session-test` starts fresh QEMU processes using a private
test disk. The runner sends commands over the actual serial transport.
It checks separate registry reply queues with equal tokens, rejects
mutations over the diagnostic connection and verifies that the counter is
unchanged. It observes process recovery while the shell is silent, reopens a committed file after reboot, corrupts the
newest record in the fixture, verifies fallback and verifies that deletion
survives another reboot. Transcripts live under
`target/brizna/session-test/`. The runner does not use the session disk
created by `cargo xtask run`.

Use `BRIZNA_CPUS=1`, 2, 4 or 8 to exercise different CPU counts with
`cargo xtask test`. The runner requires unique online and LAPIC IDs
for every configured vCPU and CPU-bound Ring 3 progress across the
full expected CPU mask. The hosted workflow covers 1, 2 and 4 vCPUs
and runs the serial session on 4 vCPUs.
