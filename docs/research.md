# Research and design

- [Limine protocol](https://github.com/limine-bootloader/limine-protocol/blob/trunk/PROTOCOL.md)
  and [Limine v12.11.1](https://github.com/limine-bootloader/limine/releases/tag/v12.11.1)
  define the ELF entry, request markers, boot memory types, stack and direct-map
  lifetime, and the initial CPU state. Brizna explicitly requests base revision
  6 and four-level paging. The independently maintained
  [limine 0.6.5](https://docs.rs/limine/0.6.5/limine/) bindings require nightly
  for pointer metadata. Brizna uses a small set of C-layout request and
  response types based on the official specification to keep stable Rust.
- The [Rust target documentation](https://doc.rust-lang.org/rustc/platform-support/x86_64-unknown-none.html)
  specifies the bare-metal ELF target, kernel code model, integer calling
  convention and no red zone. [The Rustonomicon](https://doc.rust-lang.org/nomicon/)
  describes raw-pointer and aliasing requirements.
- The [Intel SDM, Volume 3](https://www.intel.com/content/www/us/en/developer/articles/technical/intel-sdm.html)
  is the reference for IA-32e paging, descriptor and task-state tables,
  exception error codes, interrupt frames, privilege checks and IRETQ.
  The [AMD64 Programmer's Manual](https://www.amd.com/en/search/documentation/hub.html)
  provides the corresponding AMD architecture reference.
- The [QEMU invocation reference](https://www.qemu.org/docs/master/system/invocation.html)
  documents pflash, headless serial, accelerator selection and local GDB.
  QEMU's [isa-debug-exit implementation](https://gitlab.com/qemu-project/qemu/-/blob/master/hw/misc/debugexit.c)
  defines the exit status encoding used by the host runner.
- [seL4 IPC](https://docs.sel4.systems/Tutorials/ipc.html) and
  [seL4 fault handlers](https://docs.sel4.systems/Tutorials/fault-handlers.html)
  inform the planned split between kernel delivery and user-space recovery
  policy. No seL4 or Redox implementation code is used.
- The [System V ELF ABI](https://gabi.xinuos.com/elf/07-pheader.html) defines
  the loadable segments and zero-fill semantics for a future static loader.
  The [OSDev wiki](https://wiki.osdev.org/) is a secondary cross-reference.

## Implementation order

1. Boot a pinned, UEFI-only image and exercise architectural tables with INT3.
2. Derive bounded frame ownership from the memory map. Retain all Limine data
   while boot-created mappings and modules are referenced.
3. Establish private lower-half paging, then interrupt-driven context switching.
4. Load static user ELFs. Use a small interrupt gate for syscall entry, and
   keep IPC authority local to each process.
5. Deliver user faults through the kernel. Keep restart decisions in user space.
