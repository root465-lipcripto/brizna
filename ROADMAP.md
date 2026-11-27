# Roadmap

The current 0.0.1 snapshot exercises UEFI boot, memory management, Ring 3
scheduling, process-local IPC authority, user services and a real service
restart. See [development status](docs/status.md) for the observed scope.

Next milestones:

1. Extract the one-service recovery demo into a reusable service registry
   with bounded client cancellation and reconnect behavior.
2. Add receive deadlines and complete endpoint/process lifecycle stress.
3. Add controlled console input and a real Ring 3 shell.
4. Add guard pages to per-process kernel stacks and broaden CPU-state tests.
5. Qualify an experimental 0.1.0 release with the expanded test matrix.

SMP, networking, persistent storage, POSIX compatibility, dynamic
linking, graphics, USB, Secure Boot and physical-hardware qualification
are outside the initial release.
