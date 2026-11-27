# Capabilities

Each process has twenty-four kernel-owned capability slots. Handles are
monotonic positive integers assigned once during a boot and resolved
only in the current process's table. Object IDs and endpoint slot
indices are never user authority. A process can hold endpoint Send,
Receive and Delegate rights, or Spawn and Delegate rights for a specific
boot-registered program.

The kernel checks object type and required rights before operations.
Duplication and child grants require Delegate and can only reduce rights.
A child receives up to six fresh handles in RDI, RSI, RDX, RCX, R8 and R9. Closing a
handle deletes only that entry. Other delegated handles remain usable
until object closure. Endpoint references are counted until the last
capability is released. The project does not implement transitive revocation.

A lifecycle endpoint uses Monitor in place of Send. With Monitor a
holder can subscribe that endpoint to a child it creates. The kernel
reserves a bounded queue entry and holds a reference until the child
exits. Normal Send never injects a lifecycle record.


The creator of an endpoint holds Cancel authority and can attenuate or
delegate it. Device capabilities have typed Read and Write rights. Init
grants the serial shell console and disk rights; ordinary service instances
receive only the endpoints needed for their work.
