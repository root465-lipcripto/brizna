# Current limits

- **Platform.** The supported development target is a single x86-64 CPU
  under QEMU's i440FX PC with OVMF and a local APIC. The physical frame
  bitmap covers the first 4 GiB. The clock reports APIC ticks.
- **Execution.** One integer thread per process. FPU, SIMD, TLS, SMP,
  dynamic linking, POSIX and Linux compatibility remain out of scope.
  Entry and idle stacks have guard pages. The boot and emergency stacks
  retain their separate early-boot arrangements.
- **IPC.** Messages have a fixed size. Waiting receives accept a deadline
  and can be cancelled by a holder of that endpoint's Cancel right.
  Send remains non-blocking. Capability grants happen through spawn and
  local duplication. The protocol has no transitive revocation.
- **Recovery.** The registry handles four service instances from the
  boot-granted catalog and grants its client connection to the shell.
  Restarts create fresh process memory. Dynamic entries are volatile.
- **Console and storage.** Console input uses COM1. The raw IDE disk
  stores up to eight small flat files using alternate CRC-protected
  records. Multiple writers, real hardware, directories and POSIX
  filesystem semantics have no implementation here.
- **Qualification.** The project is a development snapshot for QEMU.
  Verification exercises real guest CPU protections and storage
  operations. Formal or production security qualification is out of scope.
