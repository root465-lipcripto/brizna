#![no_std]
#![no_main]

use libbrizna::{
    abi::{self, QUEUE_DEPTH, call, error, rights},
    close, duplicate, endpoint, exit, receive, send, spawn, syscall, write,
};

#[unsafe(no_mangle)]
extern "C" fn _start(test: u64, peer: u64) -> ! {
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
    exit(0)
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    exit(255)
}
