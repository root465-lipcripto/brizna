# Changelog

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
