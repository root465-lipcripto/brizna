# Current limits

- **Platform.** The supported development target is one to eight x86-64
  vCPUs under QEMU's i440FX PC with OVMF and local APIC timers. The physical frame
  bitmap covers the first 4 GiB. The clock reports APIC ticks.
- **Execution.** One integer thread per process. FPU, SIMD, TLS,
  dynamic linking, POSIX and Linux compatibility remain out of scope.
  Per-CPU entry, idle and double-fault stacks have guard pages. Early
  boot retains the firmware-provided bootstrap stack arrangement.
- **SMP.** A global kernel lock serializes dispatch. Idle wakeups poll on
  local timer ticks. CPU hotplug, reschedule IPIs and live page-table
  changes across CPUs are outside this implementation.
- **IPC.** Messages have a fixed size. Waiting receives accept a deadline
  and can be cancelled by a holder of that endpoint's Cancel right.
  Send remains non-blocking. Capability grants happen through spawn and
  local duplication. The protocol has no transitive revocation.
- **Recovery.** The registry handles four service instances from the
  boot-granted catalog. The shell and the diagnostic have separate channels
  configured at boot. Arbitrary clients cannot discover or open connections
  at runtime. Restarts create fresh process memory. Dynamic entries are volatile.
- **Console and storage.** Console input uses COM1. The raw IDE disk
  stores up to eight small flat files using alternate CRC-protected
  records. Multiple writers, real hardware, directories and POSIX
  filesystem semantics have no implementation here.
- **Qualification.** The project is a development snapshot for QEMU.
  Verification exercises real guest CPU protections and storage
  operations. Formal or production security qualification is out of scope.
