#![no_std]
#![no_main]

use libbrizna::{
    abi::{QUEUE_DEPTH, error},
    exit, receive, receive_for, send,
};

#[unsafe(no_mangle)]
extern "C" fn _start(request: u64, reply: u64) -> ! {
    assert_eq!(send(request, 0, 0), Err(error::DENIED));
    assert_eq!(receive(reply, false), Err(error::DENIED));
    for value in 0..QUEUE_DEPTH as u64 {
        let received = receive(request, true).unwrap();
        assert_eq!(
            (received.sender, received.tag, received.value),
            (1, 10, value)
        );
    }
    send(reply, 11, QUEUE_DEPTH as u64).unwrap();
    let next = receive(request, true).unwrap();
    assert_eq!((next.sender, next.tag, next.value), (1, 12, 123));
    send(reply, 13, next.value + 1).unwrap();
    assert_eq!(receive_for(request, 200), Err(error::CANCELLED));
    send(reply, 14, 0).unwrap();
    exit(0)
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    exit(255)
}
