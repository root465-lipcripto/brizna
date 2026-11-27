# Roadmap

Development uses bootable milestones. A version is judged by its guest
tests and the features in its README.

1. Verify the Limine UEFI handoff, descriptor tables and serial diagnostics.
2. Add frame ownership, owned virtual mappings and a bounded heap.
3. Switch integer contexts from a timer interrupt.
4. Load independent static ELF processes and enter Ring 3 with an interrupt
   syscall ABI and isolated faults.
5. Enforce per-process capability rights on bounded IPC.
6. Bootstrap user-space init, libbrizna and basic services.
7. Dispatch fault notifications to a user-space supervisor and verify that
   a bounded restart leaves unrelated processes alive.
8. Publish an experimental 0.1.0 release after the recovery suite passes.

SMP, networking, storage drivers, POSIX compatibility, dynamic linking,
graphics drivers, USB, Secure Boot and physical hardware qualification are
outside the initial release.
