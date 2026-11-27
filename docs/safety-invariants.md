# Safety invariants

- Each CPU keeps maskable interrupts disabled until its descriptor and
  stack state is complete. Bootstrap and panic logging
  uses bounded polled I/O without allocation or a lock.
- Descriptor tables and the TSS have a permanent kernel mapping. The double
  fault IST points to a separate aligned kernel stack.
- Rust borrows the assembly interrupt frame only during dispatch. Entry
  stubs normalize error codes and align the stack before the SysV call.
  The return pointer must identify a complete, validated interrupt frame.
- Limine boot memory and response objects are trusted handoff data. Brizna
  retains the response storage and does not reclaim it.
- Port I/O, descriptor loads and control register reads execute in Ring 0.
  Privileged assembly is contained in the architecture module.

- Frame releases must refer to an allocated Limine usable frame. Page-table
  modifications are serialized by the dispatcher lock. CR3 roots share supervisor
  mappings, and an active root is never freed.
- The supervisor heap has dedicated backing frames and page-table branches.
  A heap token moves into the allocator on free, and no heap mutation occurs
  concurrently with an interrupt path.

- User ELF bytes come from retained Limine modules. Occupied image pages
  are mapped with immutable initial modes, written only through owned
  physical frames during load, and released on partial failure.
- The local entry stack and interrupt frame stay mapped when CR3 switches.
  No floating-point or SIMD context is live. CR0.TS and the bare-metal
  target's integer calling convention enforce this initial restriction.
- Bounded debug writes copy page by page into kernel storage. Kernel
  logging owns all message markers and escapes user control characters.

- An endpoint slot can be reused only when all capability and monitored
  child references are gone. A blocked receiver holds a capability in its
  own live table. Endpoint closure wakes that receiver before reclamation.
- Spawn validates all grant rights and destination authority before making
  the child runnable. A notification reservation holds a bounded queue
  slot until the child terminates or spawn rolls back.
- User exit and fault switch to the kernel root before freeing the former
  address space. Dispatch holds the lock through context selection and CR3
  switch, and releases it before the assembly return.
- Trace export contains PIDs, event tags and bounded metadata. No raw
  virtual addresses or user message payloads are included in trace records.

- Per-CPU kernel-entry, idle and double-fault stacks share supervisor-only
  mappings across all CR3 roots. Their two guard pages remain unmapped.
  TSS RSP0 points to the current CPU's kernel-entry stack.
- ATA PIO touches one device on the QEMU primary channel. Syscall
  dispatch checks the whole user buffer and the bounded sector-range
  before port I/O. All command and status paths use finite polling.
