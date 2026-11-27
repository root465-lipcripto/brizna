# Development status

Current version: 0.0.1 development snapshot.

| Subsystem | State | Verification |
| --- | --- | --- |
| UEFI boot, serial and IDT/GDT/TSS | Implemented and tested | Limine boot, readback of architectural state, INT3 return |
| Frames, paging and heap | Implemented and tested | Exhaustion and reuse, CR3 isolation, heap accounting and permission probes |
| Scheduler and Ring 3 | Implemented and tested | Two busy user ELFs progress across APIC timer interrupts and faults |
| Static ELF and syscall ABI | Implemented and tested | Parser tests, real ELF startup, checked user buffers and invalid syscall rejection |
| Capabilities and IPC | Implemented and tested | Attenuation, stale and invalid handles, type and rights checks, FIFO, queue bounds and blocking |
| User init and RAMFS | Implemented and tested | Independent ELF programs and filesystem operations through IPC |
| Service supervision | Implemented and tested for the bundled service | Real invalid opcode, authorized lifecycle delivery, replacement PID, heartbeat and restart limit |
| Trace | Implemented and tested | Bounded ring, serial export, host text/JSON parser and recovery reconstruction |
| General service supervisor and client recovery API | Partial | One registered service fixture and bounded client retry |
| Interactive shell, SMP, drivers and production qualification | Pending or out of scope | See [limits](limitations.md) |

The normal boot image has a distinct smoke test. The guest-test build
also requires ordered assertions, matching structured recovery events
and the expected QEMU debug-exit status. The snapshot is kept on the
development version while the general recovery and interactive userland
interfaces remain incomplete.
