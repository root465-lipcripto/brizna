#![no_std]
#![no_main]

use libbrizna::{
    abi::{self, fixture},
    exit,
};

#[unsafe(no_mangle)]
extern "C" fn _start(which: u64) -> ! {
    // These controlled fixtures run only inside the guest-test build.
    if which == 4 {
        // SAFETY: this guest-only fixture verifies hardware write-protection
        // of its own executable mapping. The kernel must contain the fault.
        unsafe {
            core::arch::asm!("mov byte ptr [{}], 0xcc", in(reg) 0x0040_0000u64, options(nostack));
        }
        exit(253);
    }
    if which == 5 {
        let address = abi::STACK_TOP - 256;
        // SAFETY: the guest deliberately attempts instruction fetch on its
        // own writable stack. INT3 is the fallback if NX was misconfigured.
        unsafe {
            core::arch::asm!("mov byte ptr [{address}], 0xcc", "jmp {address}",
                address = in(reg) address, options(noreturn));
        }
    }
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
