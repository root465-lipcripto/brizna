# Service registry

The interactive session starts a Ring 3 registry that owns four service
slots. Each registered entry has a short name, an allowed program
capability, a current PID, private request and reply endpoints and a
restart budget between zero and three. The boot catalog supplies an echo
recipe and a stateful counter recipe. Clients can register, look up,
list, query, call and stop those service instances through the registry
protocol. The current session grants that protocol to one client shell.

The registry uses a kernel-only endpoint for lifecycle notifications.
It polls notifications between calls and uses a short receive deadline
for its request queue, so it can restart a failed service when the client
sends no further requests. Recovery allocates new endpoints for that
service and leaves other service entries and private state alone.
Instance PIDs and correlation tokens distinguish a new reply from an
old reply. A timed-out client detects failure and can issue a new request.
Incomplete operations are not replayed. A service becomes unavailable
once its restart budget is consumed or allocation of a replacement fails.
A requested stop removes the entry when its lifecycle notification arrives.

Init holds the stable client-facing endpoints and monitors the registry
itself. If the registry terminates, init can make one attempt to start it
with the default recipes. The catalog and dynamic service state are
volatile, including across registry restarts. The initial recovery demo
still exercises the independent supervisor used by guest-test.
