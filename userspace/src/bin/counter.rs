#![no_std]
#![no_main]

use libbrizna::{abi::service, exit, receive, send};

#[unsafe(no_mangle)]
extern "C" fn _start(request: u64, reply: u64) -> ! {
    let mut count = 0u64;
    loop {
        let message = receive(request, true).unwrap();
        let correlation = message.tag & !0xff;
        match message.tag & 0xff {
            service::PING => {
                count = count.wrapping_add(message.value);
                send(reply, correlation | service::PONG, count).unwrap();
            }
            service::STOP => exit(0),
            service::FAIL => {
                // SAFETY: a deliberate test of recovery in this guest process.
                unsafe { core::arch::asm!("ud2", options(noreturn)) }
            }
            _ => exit(2),
        }
    }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    exit(255)
}
