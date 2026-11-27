#![no_std]
#![no_main]

use libbrizna::{
    abi::{Message, error, registry as protocol, rights, service},
    clock, close, endpoint, exit, monitor_endpoint, receive, receive_for, send, spawn_monitored,
    write,
};

#[derive(Clone, Copy)]
struct Instance {
    pid: u64,
    request: u64,
    reply: u64,
}

impl Instance {
    fn close(self) {
        close(self.request).unwrap();
        close(self.reply).unwrap();
    }
}

struct Entry {
    name: u64,
    program: u64,
    limit: u64,
    restarts: u64,
    instance: Option<Instance>,
    removing: bool,
}

struct Registry {
    entries: [Option<Entry>; protocol::CAPACITY as usize],
    notice: u64,
    echo: u64,
    counter: u64,
    service_sequence: u32,
}

impl Registry {
    fn create(program: u64, notice: u64) -> Result<Instance, i64> {
        let request = endpoint()?;
        let reply = match endpoint() {
            Ok(reply) => reply,
            Err(error) => {
                close(request).unwrap();
                return Err(error);
            }
        };
        match spawn_monitored(
            program,
            &[(request, rights::RECEIVE), (reply, rights::SEND)],
            notice,
        ) {
            Ok(pid) => Ok(Instance {
                pid,
                request,
                reply,
            }),
            Err(error) => {
                close(request).unwrap();
                close(reply).unwrap();
                Err(error)
            }
        }
    }

    fn register(&mut self, name: u64, recipe: u64, limit: u64) -> (u64, u64) {
        if protocol::key_name(&name.to_le_bytes()).is_none() || limit > 3 {
            return (protocol::INVALID, 0);
        }
        let program = match recipe {
            protocol::ECHO => self.echo,
            protocol::COUNTER => self.counter,
            _ => return (protocol::INVALID, 0),
        };
        if self.find(name).is_some() {
            return (protocol::EXISTS, 0);
        }
        let Some(slot) = self.entries.iter_mut().find(|entry| entry.is_none()) else {
            return (protocol::FULL, 0);
        };
        let Ok(instance) = Self::create(program, self.notice) else {
            return (protocol::FULL, 0);
        };
        *slot = Some(Entry {
            name,
            program,
            limit,
            restarts: 0,
            instance: Some(instance),
            removing: false,
        });
        (protocol::OK, instance.pid)
    }

    fn find(&self, name: u64) -> Option<usize> {
        self.entries
            .iter()
            .position(|entry| entry.as_ref().is_some_and(|entry| entry.name == name))
    }

    fn lifecycle(&mut self, notice: Message) {
        assert_eq!(notice.sender, 0);
        let Some(slot) = self.entries.iter_mut().find(|slot| {
            slot.as_ref()
                .and_then(|entry| entry.instance)
                .is_some_and(|instance| instance.pid == notice.value)
        }) else {
            return;
        };
        let entry = slot.as_mut().unwrap();
        entry.instance.take().unwrap().close();
        if entry.removing {
            *slot = None;
        } else if entry.restarts < entry.limit {
            entry.restarts += 1;
            entry.instance = Self::create(entry.program, self.notice).ok();
            let _ = write(if entry.instance.is_some() {
                "registry restarted a service"
            } else {
                "registry could not restart a service"
            });
        } else {
            let _ = write("registry disabled a service");
        }
    }

    fn drain_notifications(&mut self) {
        while let Ok(notice) = receive(self.notice, false) {
            self.lifecycle(notice);
        }
    }

    fn dispatch(&mut self, message: Message) -> (u64, u64) {
        let name = message.value;
        let op = message.tag & 0xff;
        let parameter = (message.tag >> 8) & 0xff_ffff;
        if op == protocol::REGISTER {
            return self.register(name, parameter & 0xff, parameter >> 8);
        }
        if op == protocol::LIST {
            return match self.entries.get(name as usize).and_then(Option::as_ref) {
                Some(entry) => (protocol::OK, entry.name),
                None => (protocol::MISSING, 0),
            };
        }
        if op == protocol::PING {
            let index = parameter & 0xff;
            let Some(instance) = self
                .entries
                .get(index as usize)
                .and_then(Option::as_ref)
                .and_then(|entry| entry.instance)
            else {
                return (protocol::OFFLINE, 0);
            };
            // Client tokens belong to separate connections. The service sees a
            // single registry connection and needs a distinct sequence of its own.
            self.service_sequence = self.service_sequence.wrapping_add(1);
            return Self::ping(
                instance,
                protocol::token(self.service_sequence),
                message.value,
            );
        }
        let Some(index) = self.find(name) else {
            return (protocol::MISSING, 0);
        };
        let entry = self.entries[index].as_mut().unwrap();
        match op {
            protocol::LIFE => (
                protocol::OK,
                entry.instance.map_or(0, |instance| instance.pid),
            ),
            protocol::LOOKUP => (protocol::OK, index as u64),
            protocol::RESTARTS => (protocol::OK, entry.restarts),
            protocol::FAULT | protocol::STOP => {
                let Some(instance) = entry.instance else {
                    if op == protocol::STOP {
                        self.entries[index] = None;
                        return (protocol::OK, 0);
                    }
                    return (protocol::OFFLINE, 0);
                };
                let tag = if op == protocol::FAULT {
                    service::FAIL
                } else {
                    service::STOP
                };
                if send(instance.request, tag, 0).is_err() {
                    return (protocol::OFFLINE, 0);
                }
                entry.removing = op == protocol::STOP;
                (protocol::OK, 0)
            }
            _ => (protocol::INVALID, 0),
        }
    }

    fn ping(instance: Instance, token: u64, value: u64) -> (u64, u64) {
        if send(instance.request, token | service::PING, value).is_err() {
            return (protocol::OFFLINE, 0);
        }
        let deadline = clock() + 16;
        loop {
            let remaining = deadline.saturating_sub(clock());
            match receive_for(instance.reply, remaining) {
                Ok(reply) if (reply.sender, reply.tag) == (instance.pid, token | service::PONG) => {
                    return (protocol::OK, reply.value);
                }
                Ok(_) if remaining > 0 => {}
                _ => return (protocol::TIMEOUT, 0),
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Channel {
    request: u64,
    reply: u64,
    can_manage: bool,
}

impl Channel {
    fn respond(self, registry: &mut Registry, message: Message) {
        registry.drain_notifications();
        let op = message.tag & 0xff;
        let (status, value) = if self.can_manage {
            registry.dispatch(message)
        } else {
            match op {
                protocol::LIST | protocol::LOOKUP | protocol::LIFE | protocol::RESTARTS => {
                    registry.dispatch(message)
                }
                protocol::REGISTER | protocol::FAULT | protocol::STOP | protocol::PING => {
                    (protocol::DENIED, 0)
                }
                _ => (protocol::INVALID, 0),
            }
        };
        let _ = send(
            self.reply,
            (message.tag & protocol::TOKEN_MASK) | status,
            value,
        );
    }
}

#[unsafe(no_mangle)]
extern "C" fn _start(
    admin_request: u64,
    admin_reply: u64,
    echo: u64,
    counter: u64,
    observer_request: u64,
    observer_reply: u64,
) -> ! {
    let admin = Channel {
        request: admin_request,
        reply: admin_reply,
        can_manage: true,
    };
    let observer = Channel {
        request: observer_request,
        reply: observer_reply,
        can_manage: false,
    };
    let mut registry = Registry {
        entries: [const { None }; protocol::CAPACITY as usize],
        notice: monitor_endpoint().unwrap(),
        echo,
        counter,
        service_sequence: 0,
    };
    assert_eq!(
        registry
            .register(u64::from_le_bytes(*b"echo\0\0\0\0"), protocol::ECHO, 2)
            .0,
        protocol::OK
    );
    assert_eq!(
        registry
            .register(u64::from_le_bytes(*b"counter\0"), protocol::COUNTER, 1)
            .0,
        protocol::OK
    );
    loop {
        registry.drain_notifications();
        // Handle at most one message per connection in a pass. When idle,
        // bound the wait on the admin queue so the observer and notices progress.
        let mut idle = true;
        for channel in [admin, observer] {
            match receive(channel.request, false) {
                Ok(message) => {
                    idle = false;
                    channel.respond(&mut registry, message);
                }
                Err(error::AGAIN) => {}
                Err(error::CLOSED) => exit(0),
                Err(_) => exit(1),
            }
        }
        if idle {
            match receive_for(admin.request, 2) {
                Ok(message) => admin.respond(&mut registry, message),
                Err(error::TIMED_OUT) => {}
                Err(error::CLOSED) => exit(0),
                Err(_) => exit(1),
            }
        }
    }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    exit(255)
}
