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
