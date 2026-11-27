# Boot

The image contains a Limine UEFI El Torito boot image and a fixed-address
ELF64 kernel. OVMF loads Limine, which maps the higher-half executable and
enters its SysV entry point in long mode. The linker places writable request
markers around the request objects and separates RW, RX and RO segments.

The kernel keeps interrupts disabled, initializes COM1 and checks the
protocol revision, requested boot stack, four-level paging, direct map and
usable memory map. Framebuffer and module responses are optional. The
kernel retains Limine's higher-half mappings and treats firmware and
bootloader-owned memory as reserved.

The kernel installs a GDT with Ring 0 and Ring 3 descriptors, a 64-bit TSS,
and an IDT. A dedicated IST stack handles double faults. The kernel reads
back the current CS, task register and long-mode control state. The guest
test build executes INT3 and checks that the exception returned to the
interrupted instruction stream.

Entry stubs normalize hardware error codes to a vector/error pair, save
all 15 general-purpose registers, clear DF before calling Rust, and align
the call stack to the AMD64 ABI. IRETQ restores the hardware frame,
including RFLAGS. No floating-point or vector state is saved.

After memory initialization the BSP prepares per-CPU guarded stacks and
publishes the application processor entry points to Limine. The processors
enter the scheduler only after their GDT, TSS, IDT and APIC timers are ready.
See [SMP](smp.md) for the boot barrier and locking model.
