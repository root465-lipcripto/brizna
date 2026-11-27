# Roadmap

Version 0.0.2 adds an interactive Ring 3 shell, guarded kernel stacks,
receive deadlines and cancellation, a name-based registry and a compact
persistent file store over the QEMU ATA controller.

Next milestones:

1. Offer independent registry connections to multiple clients.
2. Add persistent configuration for managed services and broader recovery tests.
3. Add host-independent timers, stack-overflow diagnostics and driver isolation.
4. Expand block backends and the storage format after establishing stronger
   durability tests under interrupted I/O.

The [development status](docs/status.md) describes the verified scope.
