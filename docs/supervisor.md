# Service supervision

The supervisor is a separate Ring 3 program. Init delegates spawn rights
for the heartbeat and supervised echo program. The supervisor owns
request and reply endpoints and grants each service only the rights it
needs. It also owns a kernel-only lifecycle endpoint.

A monitored spawn reserves one lifecycle queue entry before committing
the child. If the queue has no reservation capacity, spawn gives an
error and creates no process. On exit or fault the kernel posts a
record with sender zero and the child's PID. A child cannot forge that
sender. The supervisor receives the fault through the normal IPC ABI.
The kernel terminates the process and reclaims its resources without
making a restart decision.

The boot demonstration starts an echo service and an independent
heartbeat. The service responds, then executes UD2 when the authorized
fixture issues its fault request. The supervisor verifies the actual
vector and PID, checks that the failed request produced no reply,
spawns a replacement once, and sends a fresh request. Its endpoint
registration remains valid across the restart. The heartbeat must show
an increasing counter under the same PID. The second fault disables
the service according to the supervisor's restart limit of one.

The fixture's supervisor is also its client. It replaces the failed
request after a lifecycle notification and verifies the source PID of the
new response. There is no general client retry library or replay of
outstanding work. The replacement starts with fresh memory. The
demonstration shuts down its remaining processes and leaves the kernel idle.
