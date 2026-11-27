# IPC

Brizna uses bounded asynchronous endpoints with four FIFO entries each
and eight endpoint slots per guest. Each record contains three
little-endian 64-bit words: kernel-stamped sender PID, tag, and value.
The sender supplies only the latter two words.

Send returns immediately and reports −11 (again) on a full queue.
Receive can poll or block. The kernel checks all 24 destination bytes
before blocking or dequeuing. A send wakes a compatible receiver and
writes into that process's validated address space using the kernel's
direct map. Receive does not hold a lock while blocked.

An endpoint is closed when its owner exits. Queued entries are dropped
and pending receivers get −32 (closed) before endpoint storage can be
reclaimed. The last reference to any endpoint releases its slot. The
test suite exercises FIFO ordering, sender identity, bounds, a blocked
receive, rights violations, wrong object types, stale handles and
cleanup on exit.

Lifecycle endpoints reserve queue capacity for monitored children.
User processes cannot send into those queues. When the receiver still
exists, a reservation ensures one shutdown notification can be
delivered even if earlier notifications have not been consumed.
