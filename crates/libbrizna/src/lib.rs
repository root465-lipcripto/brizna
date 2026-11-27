#![no_std]

#[cfg(target_os = "none")]
use abi::call;
pub use brizna_abi as abi;

#[cfg(target_os = "none")]
pub fn syscall(number: u64, a: u64, b: u64, c: u64) -> i64 {
    let result: i64;
    // SAFETY: the Brizna ABI preserves every general-purpose register except
    // RAX. The interrupt uses the kernel stack and may access user memory.
    unsafe {
        core::arch::asm!(
            "int 0x80",
            inlateout("rax") number => result,
            in("rdi") a,
            in("rsi") b,
            in("rdx") c,
            options(nostack)
        );
    }
    result
}

#[cfg(target_os = "none")]
pub fn write(text: &str) -> i64 {
    syscall(call::WRITE, text.as_ptr() as u64, text.len() as u64, 0)
}

#[cfg(target_os = "none")]
pub fn clock() -> u64 {
    syscall(call::CLOCK, 0, 0, 0) as u64
}

#[cfg(target_os = "none")]
pub fn exit(status: u64) -> ! {
    let _ = syscall(call::EXIT, status, 0, 0);
    // SAFETY: if the kernel violated the non-returning ABI, terminate through a real invalid opcode.
    unsafe { core::arch::asm!("ud2", options(noreturn)) }
}
