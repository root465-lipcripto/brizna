# Architecture

The kernel owns memory allocation, address spaces, interrupt gates,
integer contexts, process slots, capability tables and IPC queues.
The APIC timer, COM1 UART and ATA PIO use bounded device paths in Ring 0.
Limine provides firmware handoff and initial higher-half mappings.

The scheduler has one thread per process, private lower-half paging and
a common supervisor-only higher half. The dispatcher changes CR3 and
TSS RSP0 before resuming a user thread. Each process slot and idle have
kernel stacks with unmapped pages at both ends. There can be sixteen
processes, twenty-four capabilities per process and thirty-two endpoints
with four records each. A single CPU and interrupt-gate dispatch with
IF clear serialize kernel mutations and user-range checks.

Independently linked ELF modules run init, the shell, the service
registry, echo, counter and the startup fixtures. Service discovery,
restart decisions and the persistent record format live in user space.
The kernel owns spawn, device authority, byte validation and lifecycle
delivery.
