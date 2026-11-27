# Roadmap

Version 0.0.3 adds SMP scheduling and per-CPU guarded stacks to the
interactive shell, service registry and QEMU ATA file store. The shell and
the diagnostic now use independent registry connections granted at boot.

Next milestones:

1. Add runtime discovery and connection delegation for additional registry clients.
2. Add persistent configuration for managed services and broader recovery tests.
3. Add reschedule IPIs, finer-grained synchronization and driver isolation.
4. Expand block backends and the storage format after establishing stronger
   durability tests under interrupted I/O.

The [development status](docs/status.md) describes the verified scope.
