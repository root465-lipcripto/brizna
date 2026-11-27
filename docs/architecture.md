# Architecture

The kernel owns the physical frame allocator, virtual address spaces,
interrupt gates, integer contexts, process slots, capability tables and
IPC queues. The APIC timer and checked COM1 output are the only device
functions used at runtime. Limine retains responsibility for firmware
handoff and initial higher-half mappings.

The scheduler has one thread per process, private lower-half paging
and a common supervisor-only higher half. The dispatcher changes CR3
and TSS RSP0 before resuming a user thread. There can be eight processes,
twelve capabilities per process, and eight endpoints with four records
each. A single CPU with maskable interrupts disabled in the dispatcher
serializes kernel mutation and validation of user ranges.

Independently linked ELF modules run init, a test peer, RAMFS, the
supervisor, an echo service and a heartbeat. Init holds boot-granted
program capabilities. Service discovery, RAMFS content and the restart
decision remain in user space. The kernel implements spawn, lifecycle
events, byte validation and the right to use an endpoint.
