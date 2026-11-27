# Processes

Limine supplies static ELF64 executables as read-only modules. The loader
accepts little-endian x86-64 ET_EXEC images with a file-backed entry in an
RX segment, page-disjoint R/RW/RX segments below 1 GiB and up to 2 MiB of
mapped segments. Zeroing fresh pages before copying implements BSS. Each
process has a private lower-half root, eight stack pages, an unmapped
lower guard page, one integer thread and a dedicated kernel-entry stack with guards at both ends.

The scheduler chooses an entry by table order and sets its CR3 and TSS
RSP0 before returning via IRETQ. The process ID increases monotonically
within a boot and is independent of its slot. A user exception destroys
its address space after switching off the old CR3. The guest suite
observes protection faults on kernel text, an unrelated process's
private address and the stack guard, then verifies that both CPU-bound
user tasks continued executing and that frame accounting recovered.
Kernel exceptions halt safely. The current runtime does not save
FPU, vector or TLS state.
