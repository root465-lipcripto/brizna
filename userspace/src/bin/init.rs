#![no_std]
#![no_main]

use libbrizna::{
    abi::{self, call, error},
    exit, syscall, write,
};

#[unsafe(no_mangle)]
extern "C" fn _start(test: u64) -> ! {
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
    exit(0)
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    exit(255)
}
