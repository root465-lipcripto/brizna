#![no_std]
#![no_main]

use libbrizna::{abi::service, exit, receive, send};

#[unsafe(no_mangle)]
extern "C" fn _start(request: u64, reply: u64) -> ! {
    loop {
        let message = receive(request, true).unwrap();
        match message.tag {
            service::PING => send(reply, service::PONG, message.value + 1).unwrap(),
            service::FAIL => {
                // SAFETY: a deliberate guest-only fixture. The process must
                // terminate through the CPU's invalid opcode exception.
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
