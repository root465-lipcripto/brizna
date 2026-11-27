#![no_std]
#![no_main]

core::arch::global_asm!(
    ".section .text",
    ".global _start",
    "_start:",
    "xor r12d, r12d",
    "2:",
    "inc r12",
    "pause",
    "jmp 2b",
);

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    loop {
        core::hint::spin_loop();
    }
}
