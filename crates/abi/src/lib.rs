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
    pub const ENDPOINT: u64 = 5;
    pub const SEND: u64 = 6;
    pub const RECEIVE: u64 = 7;
    pub const CAP_CLOSE: u64 = 8;
    pub const CAP_DUP: u64 = 9;
    pub const SPAWN: u64 = 10;
}

pub mod error {
    pub const DENIED: i64 = -1;
    pub const INVALID_HANDLE: i64 = -9;
    pub const AGAIN: i64 = -11;
    pub const NO_MEMORY: i64 = -12;
    pub const FAULT: i64 = -14;
    pub const INVALID: i64 = -22;
    pub const CLOSED: i64 = -32;
    pub const NO_SYSCALL: i64 = -38;
    pub const WRONG_TYPE: i64 = -88;
}

pub mod fixture {
    pub const PRIVATE_PAGE: u64 = 0x6000_0000;
    pub const KERNEL_TEXT: u64 = 0xffff_ffff_8000_1000;
}

pub const QUEUE_DEPTH: usize = 4;
pub const MAX_GRANTS: usize = 4;
pub const MESSAGE_BYTES: usize = 24;

pub mod rights {
    pub const SEND: u64 = 1;
    pub const RECEIVE: u64 = 2;
    pub const DELEGATE: u64 = 4;
    pub const SPAWN: u64 = 8;
    pub const MONITOR: u64 = 16;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Message {
    pub sender: u64,
    pub tag: u64,
    pub value: u64,
}

impl Message {
    pub fn bytes(self) -> [u8; MESSAGE_BYTES] {
        let mut bytes = [0; MESSAGE_BYTES];
        for (word, target) in [self.sender, self.tag, self.value]
            .into_iter()
            .zip(bytes.chunks_exact_mut(8))
        {
            target.copy_from_slice(&word.to_le_bytes());
        }
        bytes
    }
}

pub mod ramfs {
    pub const CREATE: u64 = 1;
    pub const LOOKUP: u64 = 2;
    pub const READ: u64 = 3;
    pub const WRITE: u64 = 4;
    pub const LIST: u64 = 5;
    pub const REMOVE: u64 = 6;
    pub const STOP: u64 = 7;
    pub const OK: u64 = 0;
    pub const MISSING: u64 = 1;
    pub const EXISTS: u64 = 2;
    pub const FULL: u64 = 3;
    pub const INVALID: u64 = 4;
    pub const FILES: usize = 4;
    pub const WORDS: usize = 4;

    pub const fn arguments(operation: u64, file: u8, word: u8) -> u64 {
        operation | ((file as u64) << 8) | ((word as u64) << 16)
    }
}

pub mod lifecycle {
    pub const EXIT: u64 = 0x100;
    pub const FAULT: u64 = 0x200;
}

/// Tags understood by the example supervisor, service and heartbeat.
pub mod service {
    pub const PING: u64 = 1;
    pub const PONG: u64 = 2;
    pub const FAIL: u64 = 3;
    pub const HEARTBEAT: u64 = 4;
    pub const PULSE: u64 = 5;
    pub const STOP: u64 = 6;
    pub const STOPPED: u64 = 7;
    pub const RECOVERED: u64 = 8;
}
