# Service registry

The interactive session starts a Ring 3 registry that owns four service
slots. Each registered entry has a short name, an allowed program
capability, a current PID, private request and reply endpoints and a
restart budget between zero and three. The boot catalog supplies an echo
recipe and a stateful counter recipe. Clients can register, look up,
list, query, call and stop those service instances through the registry
protocol.

Init provisions two connections at boot. Each has its own bounded request
and reply endpoints. The shell can manage and call services. A separate
Ring 3 diagnostic process can only list, look up and read service status.
In particular it cannot ping the stateful counter, because a ping can
change its state. Each client holds Send on its own request endpoint and
Receive on its own reply endpoint, without Delegate. The registry decides
permissions from the request endpoint it read, then replies on that
connection. Client-supplied tags do not choose the reply endpoint.

Run `regcheck` in the serial shell to exercise both connections. The shell
leaves its own reply pending while the diagnostic sends requests with the
same correlation token. It checks that the registry rejects register,
fault, stop and ping from the diagnostic and still accepts queries. The
registry assigns a separate token sequence to calls it forwards to a service.
It serves at most one queued request per connection in each polling pass
and bounds its idle wait on the shell queue to two ticks. Service calls are
still synchronous within the registry.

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

Init holds both pairs of client-facing endpoints and monitors the registry
itself. If the registry terminates, init can make one attempt to start it
with the default recipes. The catalog and dynamic service state are
volatile, including across registry restarts. The initial recovery demo
still exercises the independent supervisor used by guest-test.
