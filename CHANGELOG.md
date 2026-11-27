# Changelog

## 0.0.3 (development)

- Give the shell and a read-only diagnostic separate registry connections, checked with `regcheck`.

- Start up to eight logical CPUs through the Limine multiprocessor protocol.
- Dispatch Ring 3 processes concurrently with per-CPU descriptors, stacks and timers.
- Verify CPU bring-up and overlapping user progress, and expose the online CPU count in the shell.

## 0.0.2 (development)

- Boot a Ring 3 serial shell with capability-gated COM1 and ATA access.
- Register named services from a boot-granted catalog and restart them independently.
- Support IPC receive deadlines and endpoint-authorized cancellation.
- Map supervisor-only, non-executable stacks with guard pages at both ends.
- Persist small records across QEMU boots and recover the older valid copy after corruption.

## 0.0.1 (development)

- Added the freestanding Rust kernel, Limine UEFI image and COM1 diagnostics.
- Added x86-64 descriptor tables, exception stubs and a QEMU test harness.
- Added physical frame ownership, private paging roots and a mapped kernel heap.
- Added periodic local-APIC scheduling of independently stacked kernel tasks.
- Added static ELF loading, Ring 3 preemption, syscall entry and per-process faults.
- Added process-local capabilities, child grants and bounded blocking IPC.
- Added a separate volatile RAM filesystem service exercised by init over IPC.
- Added a Ring 3 supervisor with fault notifications, a bounded restart policy and heartbeat verification.
- Added bounded kernel tracing, structured recovery validation and a boot check for the normal ISO.
