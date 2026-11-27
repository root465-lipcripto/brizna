# Current limits

- **Platform.** UEFI x86-64, one logical CPU, and QEMU's PC machine with
  OVMF and a local APIC. The 4 GiB frame bitmap limits usable physical
  memory. The timer counts APIC periods and has no wall-clock calibration.
- **Execution.** One integer thread per process. No FPU, SIMD, TLS,
  dynamic linking, POSIX emulation or Linux executable compatibility.
  User stacks have an unmapped guard. The per-process kernel-entry
  stacks are statically reserved and have no individual guard pages.
- **IPC.** Fixed-size messages, bounded queues and local capabilities.
  Blocking receives have no timeout or cancellation syscall. Capability
  grants happen through spawn and local duplication. There is no
  transitive revocation or general service discovery.
- **Recovery.** The bundled supervisor exercises one registered service.
  It handles the test client's failed request with a bounded new request
  and enforces one restart. Persistent service state, a reusable client
  reconnection library and a multi-service policy remain future work.
- **Console and storage.** COM1 output through the kernel is available.
  Interactive input and a shell are pending. RAMFS is volatile and has
  no persistent storage support.
- **Security.** HW permissions and kernel-side capability checks are
  exercised in QEMU. The project is a development snapshot intended
  for disposable guests. It has no formal verification or production
  security qualification.
