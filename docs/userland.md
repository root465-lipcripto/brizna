# User space

Brizna loads an independent init ELF. Init receives program capabilities
and starts services through the same typed spawn ABI as other processes.
Each program uses the no-std `libbrizna` wrappers. Debug output goes to
a bounded kernel serial syscall with caller attribution.

The RAMFS executable keeps up to four files in its own address space.
A name is a nonzero 64-bit key, which can hold up to eight ASCII bytes.
Each file stores up to four eight-byte words. Listing uses slot indices.
Sparse words read as zero up to the highest written word. Clients send
an operation, file slot and word index in the tag and one value in the
payload. The service handles create, lookup, read, write, list and remove
with explicit status replies. Init exercises all six operations and the
full-table case. Data is volatile and tied to the service process.

The normal image also starts the [serial shell and file store](console-storage.md)
and the [service registry](registry.md). They are separate from the early
RAMFS and service recovery fixtures.
