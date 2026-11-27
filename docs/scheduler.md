# Scheduler

Each logical CPU has a periodic local APIC timer. A timer interrupt saves
the current integer context and chooses a runnable process in round-robin
order. The shared dispatcher lock protects process state and prevents one
process from being assigned to two CPUs. A yield uses the same selection
rule. A timer prods idle CPUs to look for newly ready processes.

Only the BSP increments the public APIC clock and advances receive
deadlines. IPC delivery, deadline, closure and cancellation all remove
their wait under the same lock. Lower-half mappings remain private and
immutable during execution, and CR3 changes are local to the CPU
selecting a process.

The guest suite samples R12 from independently loaded CPU-bound workers.
Their loops increment R12 and pause without yielding. SMP tests require
a sample from every enabled CPU and overlapping assignments on distinct
CPUs. The one-CPU variant runs two workers on one CPU. Both variants
require progress after process isolation faults.
