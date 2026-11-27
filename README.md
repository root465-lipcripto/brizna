# Brizna

<img src="assets/brizna.svg" width="80" height="80" alt="Brizna grass blade logo">

Small kernel. Independent services.

Brizna is an experimental x86-64 microkernel project written in Rust. Its
design explores capability-based isolation, message passing and recoverable
user-space services.

**Status** · 0.0.1 development snapshot.

The kernel boots through Limine under QEMU/OVMF, validates the firmware
memory map, initializes COM1 and installs its own GDT, IDT and TSS. The
guest test build exercises a real CPU breakpoint exception. Brizna owns
physical frames, a mapped kernel heap and private lower-half page tables.
A timer preempts separate static ELF processes in Ring 3. User code can
enter the kernel through a versioned interrupt ABI. Independent programs
exchange messages through bounded, capability-checked IPC. Service recovery
is a later milestone.

```mermaid
flowchart LR
    OVMF --> Limine --> Kernel["Ring 0 · Brizna"]
    Kernel --> Tables["GDT · IDT · TSS"]
    Kernel --> Scheduler["APIC scheduler"]
    Scheduler --> Init["Ring 3 · init ELF"]
    Kernel --> Serial["COM1"]
    Serial --> QEMU["QEMU serial capture"]
```

## Quick start

On x86-64 Linux, install Rustup, QEMU system x86, OVMF, xorriso, curl and
standard GNU archive/hash tools. On Ubuntu the relevant guest packages are
`qemu-system-x86`, `ovmf` and `xorriso`. The toolchain file selects stable
Rust 1.97.0 and the freestanding target. Set `BRIZNA_OVMF` if your
distribution uses a different UEFI firmware path.

```sh
cargo xtask doctor
cargo xtask image
cargo xtask run
cargo xtask test
```

The normal ELF and ISO are in `target/brizna/normal/`. The first image build
downloads a checksum-pinned Limine release and subsequent builds reuse it.
Use Ctrl+C to stop an interactive QEMU run. The
[testing guide](docs/testing.md) covers the isolated guest suite and GDB.

## Project references

- [Boot sequence](docs/boot.md)
- [Memory ownership and paging](docs/memory.md)
- [Scheduler](docs/scheduler.md), [process model](docs/process-model.md) and [syscall ABI](docs/syscall-abi.md)
- [Capability model](docs/capabilities.md) and [IPC](docs/ipc.md)
- [Architecture sources](docs/research.md)
- [Kernel invariants](docs/safety-invariants.md)
- [Roadmap](ROADMAP.md) and [changelog](CHANGELOG.md)
- [Contributing](CONTRIBUTING.md) and [security reporting](SECURITY.md)

Brizna's source is available under the [MIT license](LICENSE). The ISO
includes Limine's license and third-party notices.
