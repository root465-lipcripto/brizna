# Brizna

<img src="assets/brizna.svg" width="80" height="80" alt="Brizna grass blade logo">

Small kernel. Independent services.

Brizna is an experimental x86-64 microkernel written in Rust. It explores
capability-based isolation, message passing and recoverable user-space
services.

**0.0.3 development snapshot.** Boots one to eight virtual CPUs under
QEMU and OVMF. A Ring 3 serial shell talks to a user-space service registry
over IPC and to a small persistent file store layered over an ATA driver.
A separate diagnostic can query the registry through its own read-only connection.
Services have independent restart budgets. The kernel provides isolated
paging, preemptive SMP scheduling, per-CPU guarded stacks and
capability-checked IPC with receive deadlines and cancellation.

```mermaid
flowchart LR
    OVMF --> Limine --> Kernel["Ring 0 · Brizna"]
    Kernel --> Runtime["Paging · scheduler · capabilities · IPC"]
    Runtime --> Init["Ring 3 · init"]
    Init --> Shell["Ring 3 · serial shell + file store"]
    Init --> Registry["Ring 3 · service registry"]
    Init --> Check["Ring 3 · registry diagnostic"]
    Check <-->|"read-only channel"| Registry
    Shell <-->|"bounded IPC"| Registry
    Registry --> Echo["Ring 3 · echo"]
    Registry --> Counter["Ring 3 · counter"]
    Shell --> Devices["Kernel · COM1 and ATA PIO"]
```

## Quick start

Use x86-64 Linux with Rustup, QEMU system x86, OVMF, xorriso, curl and GNU
tar and coreutils. On Ubuntu the QEMU and image packages are `qemu-system-x86`,
`ovmf` and `xorriso`. The toolchain file selects stable Rust 1.97.0 and the
freestanding target. Set `BRIZNA_OVMF` if the UEFI firmware lives elsewhere.

```sh
cargo xtask doctor
cargo xtask run
```

QEMU defaults to two vCPUs. Set `BRIZNA_CPUS=4` to boot four, or set it
to 1 for the single-CPU configuration. At `brizna>`, try `cpus`, `help`,
`services`, `regcheck`, `ping echo 41`,
`write memo hello` and `cat memo`. The disk image is created on demand at
`.local/storage.img` and kept across boots. Stop QEMU with Ctrl+C.

```sh
cargo xtask smoke
cargo xtask test
cargo xtask session-test
```

The normal ELF and ISO are written to `target/brizna/normal/`. The first
image build downloads a checksum-pinned Limine release. The
[testing guide](docs/testing.md) covers GDB, QEMU integration and tracing.

## Project references

- [Architecture](docs/architecture.md) and [research](docs/research.md)
- [Boot](docs/boot.md), [memory](docs/memory.md), [scheduler](docs/scheduler.md) and [SMP](docs/smp.md)
- [Process model](docs/process-model.md), [syscall ABI](docs/syscall-abi.md) and [capabilities](docs/capabilities.md)
- [IPC](docs/ipc.md), [serial and storage](docs/console-storage.md) and [service registry](docs/registry.md)
- [User space](docs/userland.md), [supervisor fixture](docs/supervisor.md) and [limits](docs/limitations.md)
- [Development status](docs/status.md), [roadmap](ROADMAP.md), [contributing](CONTRIBUTING.md) and [security](SECURITY.md)

Brizna is available under the [MIT license](LICENSE). The ISO includes
Limine's license and third-party notices.
