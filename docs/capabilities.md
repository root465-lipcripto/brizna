# Capabilities

Each process has twelve kernel-owned capability slots. Handles are
monotonic positive integers assigned once during a boot and resolved
only in the current process's table. Object IDs and endpoint slot
indices are never user authority. A process can hold endpoint Send,
Receive and Delegate rights, or Spawn and Delegate rights for a specific
boot-registered program.

The kernel checks object type and required rights before operations.
Duplication and child grants require Delegate and can only reduce rights.
A child receives fresh handles in RDI, RSI, RDX and RCX. Closing a
handle deletes only that entry. Other delegated handles remain usable
until object closure. Endpoint references are counted until the last
capability is released. The project does not implement transitive revocation.

A lifecycle endpoint uses Monitor in place of Send. With Monitor a
holder can subscribe that endpoint to a child it creates. The kernel
reserves a bounded queue entry and holds a reference until the child
exits. Normal Send never injects a lifecycle record.
