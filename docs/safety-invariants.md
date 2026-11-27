# Safety invariants

- The kernel runs on one boot CPU. Maskable interrupts stay disabled until
  the descriptor and stack state is complete. Bootstrap and panic logging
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
  modifications are serialized on the only CPU. CR3 roots share supervisor
  mappings, and an active root is never freed.
- The supervisor heap has dedicated backing frames and page-table branches.
  A heap token moves into the allocator on free, and no heap mutation occurs
  concurrently with an interrupt path.
