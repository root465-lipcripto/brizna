#![no_std]
#![no_main]

use libbrizna::{
    abi::{error, service},
    exit, receive, send,
};

#[unsafe(no_mangle)]
extern "C" fn _start(request: u64, reply: u64) -> ! {
    let mut pulses = 0u64;
    loop {
        pulses = pulses.wrapping_add(1);
        match receive(request, false) {
            Err(error::AGAIN) => core::hint::spin_loop(),
            Ok(message) if message.tag == service::HEARTBEAT => {
                send(reply, service::PULSE, pulses).unwrap()
            }
            Ok(message) if message.tag == service::STOP => {
                send(reply, service::STOPPED, pulses).unwrap();
                assert_eq!(receive(request, true), Err(error::CLOSED));
                exit(0)
            }
            _ => exit(2),
        }
    }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    exit(255)
}
