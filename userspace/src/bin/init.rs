#![no_std]
#![no_main]

use libbrizna::{
    abi::{self, QUEUE_DEPTH, call, error, rights},
    close, duplicate, endpoint, exit, receive, send, spawn, syscall, write,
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
    close(request).unwrap();
    close(reply).unwrap();
    let _ = write("capability-checked IPC round trip passed");
    ramfs_round_trip(ramfs);
    run_supervisor(supervisor, service, heartbeat);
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

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    exit(255)
}
