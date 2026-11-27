#![no_std]
#![no_main]

use libbrizna::{
    abi::{self, fixture},
    exit,
};

#[unsafe(no_mangle)]
extern "C" fn _start(which: u64) -> ! {
    // These controlled fixtures run only inside the guest-test build.
    let address = match which {
        1 => fixture::KERNEL_TEXT,
        2 => fixture::PRIVATE_PAGE,
        3 => abi::STACK_TOP - (abi::STACK_PAGES + 1) * abi::PAGE_SIZE,
        _ => exit(254),
    };
    // SAFETY: this deliberate architectural probe performs only a read; the
    // kernel must terminate the task if the CPU raises the expected page fault.
    unsafe {
        core::arch::asm!("mov rax, [{}]", in(reg) address, out("rax") _, options(nostack, readonly));
    }
    exit(253)
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    exit(255)
}
