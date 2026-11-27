# Brizna

<img src="assets/brizna.svg" width="80" height="80" alt="Brizna grass blade logo">

Small kernel. Independent services.

Brizna is an experimental x86-64 microkernel written in Rust, exploring
capability-based isolation, message passing and recoverable user-space
services.

**Status** · 0.0.1 development snapshot. The UEFI image boots on one virtual
CPU in QEMU. The kernel owns physical frames, page tables, a bounded heap
and an interrupt-driven scheduler. Separately loaded Ring 3 executables use
a versioned syscall ABI and process-local capabilities to communicate.

On startup, init runs an IPC exchange and exercises a volatile RAM
filesystem. A Ring 3 supervisor then observes a real service fault,
starts one replacement and verifies that an unrelated heartbeat still
runs. The demonstration cleans up its processes and the kernel enters
idle. See [limits](docs/limitations.md) for the current scope.

```mermaid
flowchart LR
    OVMF --> Limine --> Kernel["Ring 0 · Brizna"]
    Kernel --> Runtime["Paging · scheduler · capabilities · IPC"]
    Runtime --> Init["Ring 3 · init"]
    Init --> RAMFS["Ring 3 · RAMFS"]
    Init --> Supervisor["Ring 3 · supervisor"]
    Supervisor --> Service["Ring 3 · service"]
    Supervisor --> Heartbeat["Ring 3 · heartbeat"]
    Kernel --> COM1["COM1 · diagnostics and trace"]
```

## Quick start

Use x86-64 Linux with Rustup, QEMU system x86, OVMF, xorriso, curl and GNU
tar and coreutils. On Ubuntu the QEMU/image packages are `qemu-system-x86`,
`ovmf` and `xorriso`. The toolchain file selects stable Rust 1.97.0 and the
freestanding target. Set `BRIZNA_OVMF` if the UEFI firmware lives elsewhere.

```sh
cargo xtask doctor
cargo xtask image
cargo xtask run
cargo xtask test
cargo xtask smoke
```

The normal ELF and ISO live in `target/brizna/normal/`. The first image
build downloads a checksum-pinned Limine release. Subsequent builds reuse
it. Stop a foreground QEMU run with Ctrl+C. The [testing guide](docs/testing.md)
covers GDB, the test build and serial trace export.

## Boot output

```text
BOOT brizna 0.0.1
BOOT loader=Limine 12.11.1
BOOT x86_64 long mode cs=0x8 tr=0x28 GDT/IDT/TSS active
PROC syscall pid=1 cs=0x23 cpl=3
USER 4 initial service responded
FAULT user pid=6 program=service vector=6 error=0x0 address=0x0
USER 4 observed kernel notification for the terminated service
USER 4 replacement responded on the registered endpoints
USER 4 unrelated heartbeat advanced with its original PID
FAULT user pid=7 program=service vector=6 error=0x0 address=0x0
USER 4 restart limit reached, service disabled
BOOT ready
```

## Project references

- [Architecture](docs/architecture.md) and [research](docs/research.md)
- [Boot](docs/boot.md), [memory](docs/memory.md) and [scheduler](docs/scheduler.md)
- [Process model](docs/process-model.md), [syscall ABI](docs/syscall-abi.md) and [capabilities](docs/capabilities.md)
- [IPC](docs/ipc.md), [user space](docs/userland.md) and [supervisor](docs/supervisor.md)
- [Safety invariants](docs/safety-invariants.md), [development status](docs/status.md) and [roadmap](ROADMAP.md)
- [Contributing](CONTRIBUTING.md) and [security reporting](SECURITY.md)

Brizna's source is available under the [MIT license](LICENSE). The ISO
includes Limine's license and third-party notices.
