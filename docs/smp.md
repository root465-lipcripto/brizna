# SMP

Brizna boots one to eight logical x86-64 CPUs. Limine provides the list
of local APIC IDs and parks the application processors. The BSP first
allocates the scheduler's shared data and guarded stacks. It assigns
each AP a logical index and publishes the entry point with a release
store. Each AP loads its own GDT and TSS, the immutable shared IDT and
the local APIC timer. A second barrier releases them to dispatch user
contexts after all configured CPUs are online. [Limine MP protocol](https://github.com/limine-bootloader/limine-protocol/blob/trunk/PROTOCOL.md#mp-multiprocessor-feature)

Each CPU has separate supervisor-only entry, idle and double-fault
stacks. Every stack has an unmapped page at either end. The TSS entry
stack belongs to the CPU rather than to any one process. Its interrupt
frame stays local even when the selected process migrates afterward.
An architecturally privileged MSR holds the logical CPU index.

The dispatcher uses one acquire/release lock with local maskable
interrupts disabled. The scheduler assigns a runnable process to at
most one CPU, switches CR3 and copies the selected context into the
local interrupt frame before releasing the lock. User execution
proceeds independently outside that lock. This initial design
serializes kernel paths, including IPC, device I/O and frame
management. Shared supervisor mappings are established before APs
start. User mappings are immutable during execution, PCID is disabled,
and a departing CPU switches off a process CR3 before its frames can
be reclaimed. There is no TLB shootdown protocol for changing mappings
while another core is using them.

Every core receives periodic APIC interrupts. Only the BSP increments
the public clock and expires IPC deadlines. An idle CPU checks the run
queue on its own timer. Wakeups rely on that timer instead of reschedule
IPIs. This trades some wake latency for simpler synchronization.

The host checks each logical CPU's online line and unique LAPIC ID.
The guest pins one CPU-bound Ring 3 worker to each enabled CPU in SMP
tests. Timer interrupts sample each worker's increasing R12 value.
The test requires progress after isolation faults, a complete CPU
mask and samples where another worker was also assigned on a separate
CPU. A one-CPU run retains the original two-worker preemption test.
