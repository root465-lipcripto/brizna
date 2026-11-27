# Development status

**Version** 0.0.3 development snapshot.

| Subsystem | State | Verification |
| --- | --- | --- |
| UEFI, memory, APIC scheduler and Ring 3 | Implemented and tested | Limine boot, exception paths, page isolation and preemptive progress |
| SMP start and multi-CPU scheduling | Implemented and tested | Local APIC IDs, per-CPU timers and Ring 3 progress on every enabled vCPU |
| Per-CPU kernel-entry, idle and double-fault stack guards | Implemented and tested | Page-table checks of both boundaries, supervisor and NX permissions |
| Capability IPC | Implemented and tested | FIFO, authority, blocking, closure, deadline and authorized cancellation |
| COM1 shell | Implemented and tested | Scripted guest serial sessions, architectural CPL and command responses |
| Registry and per-service recovery | Implemented and tested | Registration, duplicate rejection, stop, independent restart, unaffected counter and restart budget |
| ATA PIO and persistent user-space file store | Implemented and tested | Write, reboot, corrupt-copy fallback, delete and reboot over a retained disk |
| Independent registry connections | Implemented and tested | Two boot-granted pairs, distinct replies for equal tokens, and read-only diagnostic rights |
| General client discovery and persistence | Partial | Client channels and catalog configured at boot, volatile registry state |
| Additional hardware and filesystem support | Future work | Scope described in [current limits](limitations.md) |

The hosted workflow covers formatting, host tests, target lints, ordinary
UEFI boot, kernel guest assertions and a four-boot serial/disk session.
