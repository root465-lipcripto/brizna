# Syscall ABI, version 1

Ring 3 enters through interrupt vector 0x80. RAX holds the number and
RDI, RSI and RDX hold arguments. The kernel returns a signed result in
RAX. It preserves the other integer registers and saved flags. There
are no vector or floating-point argument registers.

| Number | Name | Arguments | Result |
| --- | --- | --- | --- |
| 0 | ABI version | none | 1 |
| 1 | Exit | status | no return |
| 2 | Yield | none | 0 when scheduled again |
| 3 | Clock | none | elapsed APIC ticks |
| 4 | Debug write | pointer, length | bytes written |

Debug write is limited to 256 bytes. The kernel checks each page, uses
a local buffer and prints a single ASCII line labeled with the caller's
PID. No partial line appears on invalid input. Errors include −14
(invalid address), −22 (invalid length) and −38 (unknown syscall).

## IPC and capabilities

| Number | Name | Arguments | Result |
| --- | --- | --- | --- |
| 5 | Endpoint create | kind | new endpoint capability |
| 6 | Send | endpoint, tag, value | 0 on queueing |
| 7 | Receive | endpoint, destination, block (0 or 1) | 0 on delivery |
| 8 | Capability close | handle | 0 |
| 9 | Capability duplicate | handle, requested rights | new capability |
| 10 | Spawn | program, grant-array pointer, grant count | child PID |

Each grant is a pair of little-endian 64-bit words (handle, rights).
The maximum grant count is four. See [capabilities](capabilities.md)
and [IPC](ipc.md) for rights and queue semantics.

Endpoint creation takes a kind in RDI. Kind 0 creates a message endpoint.
Kind 1 creates a kernel-only notification endpoint with Receive, Delegate
and Monitor rights. Spawn's descriptor starts with a 64-bit optional
monitor handle (zero means absent), followed by the grant pairs. The
kernel requires Monitor on that handle and reserves notification capacity
before spawning.

Lifecycle messages have sender zero, the child PID in the value, and a
tag of 0x100 plus the low eight exit-status bits on normal exit, or 0x200
plus the x86 exception vector on a fault.
