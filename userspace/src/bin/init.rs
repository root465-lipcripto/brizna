#![no_std]
#![no_main]

use libbrizna::{
    abi::{self, QUEUE_DEPTH, call, error, rights},
    cancel_receive, clock, close, duplicate, endpoint, exit, receive, receive_for, send, spawn,
    syscall, write,
};

#[unsafe(no_mangle)]
extern "C" fn _start(
    test: u64,
    peer: u64,
    ramfs: u64,
    supervisor: u64,
    service: u64,
    heartbeat: u64,
) -> ! {
    assert_eq!(syscall(call::ABI_VERSION, 0, 0, 0), abi::VERSION as i64);
    let line = "init entered user space";
    assert_eq!(write(line), line.len() as i64);
    if test != 0 {
        assert_eq!(syscall(u64::MAX, 0, 0, 0), error::NO_SYSCALL);
        assert_eq!(syscall(call::WRITE, abi::STACK_TOP - 1, 2, 0), error::FAULT);
        assert_eq!(syscall(call::WRITE, u64::MAX, 2, 0), error::FAULT);
        assert_eq!(
            syscall(call::WRITE, abi::STACK_TOP - 1, 257, 0),
            error::INVALID
        );
        assert_eq!(
            syscall(call::SPAWN, peer, 0, abi::MAX_GRANTS as u64 + 1),
            error::INVALID
        );
        assert_eq!(
            syscall(
                call::SPAWN,
                peer,
                abi::STACK_TOP - 8,
                abi::MAX_GRANTS as u64
            ),
            error::FAULT
        );
        assert_eq!(syscall(call::YIELD, 0, 0, 0), 0);
        let line = "syscall validation and yield passed";
        assert_eq!(write(line), line.len() as i64);
    }

    let request = endpoint().unwrap();
    let reply = endpoint().unwrap();
    assert_eq!(receive(reply, false), Err(error::AGAIN));
    assert_eq!(send(peer, 0, 0), Err(error::WRONG_TYPE));
    assert_eq!(send(u64::MAX, 0, 0), Err(error::INVALID_HANDLE));
    let sender = duplicate(request, rights::SEND | rights::DELEGATE).unwrap();
    assert_eq!(
        duplicate(sender, rights::SEND | rights::RECEIVE),
        Err(error::DENIED)
    );
    assert_eq!(receive(sender, false), Err(error::DENIED));
    close(sender).unwrap();
    assert_eq!(send(sender, 0, 0), Err(error::INVALID_HANDLE));
    for value in 0..QUEUE_DEPTH as u64 {
        send(request, 10, value).unwrap();
    }
    assert_eq!(send(request, 10, 999), Err(error::AGAIN));
    let child = spawn(peer, &[(request, rights::RECEIVE), (reply, rights::SEND)]).unwrap();
    assert_eq!(
        syscall(call::RECEIVE, reply, abi::STACK_TOP - 1, 1),
        error::FAULT
    );
    let first = receive(reply, true).unwrap();
    assert_eq!(
        (first.sender, first.tag, first.value),
        (child, 11, QUEUE_DEPTH as u64)
    );
    send(request, 12, 123).unwrap();
    let second = receive(reply, true).unwrap();
    assert_eq!((second.sender, second.tag, second.value), (child, 13, 124));
    let started = clock();
    assert_eq!(receive_for(reply, 2), Err(error::TIMED_OUT));
    assert!(clock() >= started + 2);
    let no_cancel = duplicate(request, rights::SEND).unwrap();
    assert_eq!(cancel_receive(no_cancel, child), Err(error::DENIED));
    close(no_cancel).unwrap();
    let deadline = clock() + 40;
    loop {
        match cancel_receive(request, child) {
            Ok(()) => break,
            Err(error::AGAIN) if clock() < deadline => {
                syscall(call::YIELD, 0, 0, 0);
            }
            result => panic!("cancellation failed: {:?}", result),
        }
    }
    let cancelled = receive_for(reply, 40).unwrap();
    assert_eq!(
        (cancelled.sender, cancelled.tag, cancelled.value),
        (child, 14, 0)
    );
    close(request).unwrap();
    close(reply).unwrap();
    let _ = write("capability-checked IPC round trip passed");
    ramfs_round_trip(ramfs);
    run_supervisor(supervisor, service, heartbeat);
    if test == 0 {
        session(service);
    }
    exit(0)
}

fn ramfs_round_trip(program: u64) {
    use abi::ramfs::*;
    let request = endpoint().unwrap();
    let reply = endpoint().unwrap();
    let server = spawn(
        program,
        &[(request, rights::RECEIVE), (reply, rights::SEND)],
    )
    .unwrap();
    let exchange = |tag, value| {
        send(request, tag, value).unwrap();
        let message = receive(reply, true).unwrap();
        assert_eq!(message.sender, server);
        (message.tag, message.value)
    };
    let name = u64::from_le_bytes(*b"notes\0\0\0");
    assert_eq!(exchange(CREATE, name), (OK, 0));
    assert_eq!(exchange(CREATE, name), (EXISTS, 0));
    assert_eq!(exchange(LOOKUP, name), (OK, 0));
    assert_eq!(exchange(arguments(LIST, 0, 0), 0), (OK, name));
    assert_eq!(exchange(arguments(READ, 0, 1), 0), (MISSING, 0));
    let word = u64::from_le_bytes(*b"brizna!\0");
    assert_eq!(exchange(arguments(WRITE, 0, 1), word), (OK, 8));
    assert_eq!(exchange(arguments(READ, 0, 0), 0), (OK, 0));
    assert_eq!(exchange(arguments(READ, 0, 1), 0), (OK, word));
    for slot in 1..FILES {
        assert_eq!(exchange(CREATE, slot as u64), (OK, slot as u64));
    }
    assert_eq!(exchange(CREATE, 100), (FULL, 0));
    assert_eq!(exchange(REMOVE, 0), (OK, 0));
    assert_eq!(exchange(LOOKUP, name), (MISSING, 0));
    assert_eq!(exchange(STOP, 0), (OK, 0));
    close(request).unwrap();
    close(reply).unwrap();
    let _ = write("RAMFS create, lookup, read, write, list and remove passed");
}

fn run_supervisor(supervisor: u64, service: u64, heartbeat: u64) {
    let outcome = endpoint().unwrap();
    let pid = spawn(
        supervisor,
        &[
            (service, rights::SPAWN),
            (heartbeat, rights::SPAWN),
            (outcome, rights::SEND),
        ],
    )
    .unwrap();
    let message = receive(outcome, true).unwrap();
    assert_eq!(
        (message.sender, message.tag, message.value),
        (pid, abi::service::RECOVERED, 1)
    );
    close(outcome).unwrap();
    let _ = write("supervisor recovery sequence passed");
}

fn session(echo: u64) -> ! {
    use abi::bootstrap::*;
    use libbrizna::{boot_handle, monitor_endpoint, spawn_monitored};
    let admin = (endpoint().unwrap(), endpoint().unwrap());
    let observer = (endpoint().unwrap(), endpoint().unwrap());
    let diagnostic = (endpoint().unwrap(), endpoint().unwrap());
    let notice = monitor_endpoint().unwrap();
    let registry_program = boot_handle(REGISTRY).unwrap();
    let counter = boot_handle(COUNTER).unwrap();
    let register = || {
        spawn_monitored(
            registry_program,
            &[
                (admin.0, rights::RECEIVE),
                (admin.1, rights::SEND),
                (echo, rights::SPAWN),
                (counter, rights::SPAWN),
                (observer.0, rights::RECEIVE),
                (observer.1, rights::SEND),
            ],
            notice,
        )
    };
    let mut registry = Some(register().unwrap());
    let inspect = || {
        spawn_monitored(
            boot_handle(REGISTRY_CHECK)?,
            &[
                (observer.0, rights::SEND),
                (observer.1, rights::RECEIVE),
                (diagnostic.0, rights::RECEIVE),
                (diagnostic.1, rights::SEND),
            ],
            notice,
        )
    };
    let mut inspector = Some(inspect().unwrap());
    let shell = spawn_monitored(
        boot_handle(SHELL).unwrap(),
        &[
            (admin.0, rights::SEND),
            (admin.1, rights::RECEIVE),
            (boot_handle(CONSOLE).unwrap(), rights::READ | rights::WRITE),
            (boot_handle(DISK).unwrap(), rights::READ | rights::WRITE),
            (diagnostic.0, rights::SEND),
            (diagnostic.1, rights::RECEIVE),
        ],
        notice,
    )
    .unwrap();
    let mut shell_running = true;
    let mut restart = true;
    let mut restart_inspector = true;
    loop {
        let stopped = receive(notice, true).unwrap();
        assert_eq!(stopped.sender, 0);
        if stopped.value == shell {
            shell_running = false;
            let _ = write(if stopped.tag == abi::lifecycle::EXIT {
                "interactive shell exited"
            } else {
                "interactive shell stopped with an error"
            });
        } else if inspector == Some(stopped.value) {
            inspector = if restart_inspector {
                inspect().ok()
            } else {
                None
            };
            restart_inspector = false;
        } else if registry == Some(stopped.value) {
            registry = if restart { register().ok() } else { None };
            restart = false;
            let _ = write(if registry.is_some() {
                "init restarted the registry with default services"
            } else {
                "init left the registry offline"
            });
        }
        if !shell_running && registry.is_none() {
            exit(0);
        }
    }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    exit(255)
}
