# Processes

Limine supplies static ELF64 executables as read-only modules. The loader
accepts little-endian x86-64 ET_EXEC images with a file-backed entry in an
RX segment, page-disjoint R/RW/RX segments below 1 GiB and up to 2 MiB of
mapped segments. Zeroing fresh pages before copying implements BSS. Each
process has a private lower-half root, eight stack pages, an unmapped
lower guard page, one integer thread and guarded kernel entry on
whichever CPU runs it.

The scheduler chooses a process, activates its CR3 and copies its
context into the CPU-local frame for IRETQ. TSS RSP0 belongs to the CPU.
The process ID increases monotonically within a boot and is independent
of the process-table slot. A user exception switches away from the
process CR3 before freeing the address space.

The guest suite observes protection faults on kernel text, another
process's private address, a user stack guard, executable text writes
and stack execution. The CPU-bound user workers continue across these
faults. Frame accounting recovers after teardown. Kernel exceptions halt
safely. The current runtime does not save FPU, vector or TLS state.
