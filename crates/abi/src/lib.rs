#![no_std]

pub const VERSION: u64 = 1;
pub const VECTOR: u8 = 0x80;
pub const TEXT_LIMIT: usize = 256;
pub const STACK_TOP: u64 = 0x8000_0000;
pub const STACK_PAGES: u64 = 8;
pub const PAGE_SIZE: u64 = 4096;

pub mod call {
    pub const ABI_VERSION: u64 = 0;
    pub const EXIT: u64 = 1;
    pub const YIELD: u64 = 2;
    pub const CLOCK: u64 = 3;
    pub const WRITE: u64 = 4;
}

pub mod error {
    pub const FAULT: i64 = -14;
    pub const INVALID: i64 = -22;
    pub const NO_SYSCALL: i64 = -38;
}

pub mod fixture {
    pub const PRIVATE_PAGE: u64 = 0x6000_0000;
    pub const KERNEL_TEXT: u64 = 0xffff_ffff_8000_1000;
}
