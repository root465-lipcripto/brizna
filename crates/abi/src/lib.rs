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
    pub const RECEIVE_UNTIL: u64 = 11;
    pub const CANCEL_RECEIVE: u64 = 12;
    pub const BOOT_HANDLE: u64 = 13;
    pub const CONSOLE_READ: u64 = 14;
    pub const CONSOLE_WRITE: u64 = 15;
    pub const CONSOLE_READY: u64 = 16;
    pub const BLOCK_READ: u64 = 17;
    pub const BLOCK_WRITE: u64 = 18;
    pub const CPU_COUNT: u64 = 19;
}

pub mod error {
    pub const DENIED: i64 = -1;
    pub const IO: i64 = -5;
    pub const NO_DEVICE: i64 = -19;
    pub const INVALID_HANDLE: i64 = -9;
    pub const AGAIN: i64 = -11;
    pub const NO_MEMORY: i64 = -12;
    pub const FAULT: i64 = -14;
    pub const INVALID: i64 = -22;
    pub const CLOSED: i64 = -32;
    pub const NO_SYSCALL: i64 = -38;
    pub const WRONG_TYPE: i64 = -88;
    pub const TIMED_OUT: i64 = -110;
    pub const CANCELLED: i64 = -125;
}

pub mod fixture {
    pub const PRIVATE_PAGE: u64 = 0x6000_0000;
    pub const KERNEL_TEXT: u64 = 0xffff_ffff_8000_1000;
}

pub const QUEUE_DEPTH: usize = 4;
pub const MAX_GRANTS: usize = 6;
pub const MESSAGE_BYTES: usize = 24;

pub mod rights {
    pub const SEND: u64 = 1;
    pub const RECEIVE: u64 = 2;
    pub const DELEGATE: u64 = 4;
    pub const SPAWN: u64 = 8;
    pub const MONITOR: u64 = 16;
    pub const CANCEL: u64 = 32;
    pub const READ: u64 = 64;
    pub const WRITE: u64 = 128;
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

pub mod bootstrap {
    pub const REGISTRY: usize = 0;
    pub const SHELL: usize = 1;
    pub const COUNTER: usize = 2;
    pub const CONSOLE: usize = 3;
    pub const DISK: usize = 4;
    pub const REGISTRY_CHECK: usize = 5;
    pub const COUNT: usize = 6;
}

pub mod storage {
    pub const SECTOR_BYTES: usize = 512;
    pub const FILES: usize = 8;
    pub const SECTORS: u64 = 2 * FILES as u64;
}

pub mod registry {
    pub const CAPACITY: u64 = 4;
    pub const ECHO: u64 = 1;
    pub const COUNTER: u64 = 2;
    pub const REGISTER: u64 = 1;
    pub const LIFE: u64 = 2;
    pub const LIST: u64 = 3;
    pub const LOOKUP: u64 = 4;
    pub const PING: u64 = 5;
    pub const FAULT: u64 = 6;
    pub const STOP: u64 = 7;
    pub const RESTARTS: u64 = 8;

    pub const OK: u64 = 0;
    pub const MISSING: u64 = 1;
    pub const EXISTS: u64 = 2;
    pub const FULL: u64 = 3;
    pub const INVALID: u64 = 4;
    pub const OFFLINE: u64 = 5;
    pub const TIMEOUT: u64 = 6;
    pub const DENIED: u64 = 7;
    pub const TOKEN_MASK: u64 = 0xffff_ffff_0000_0000;

    pub const fn token(sequence: u32) -> u64 {
        (sequence as u64) << 32
    }

    pub fn name_key(name: &str) -> Option<u64> {
        let mut bytes = [0; 8];
        if !(1..=bytes.len()).contains(&name.len())
            || !name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
        {
            return None;
        }
        bytes[..name.len()].copy_from_slice(name.as_bytes());
        Some(u64::from_le_bytes(bytes))
    }

    pub fn key_name(bytes: &[u8; 8]) -> Option<&str> {
        let used = bytes.iter().position(|&byte| byte == 0).unwrap_or(8);
        let text = core::str::from_utf8(&bytes[..used]).ok()?;
        (name_key(text) == Some(u64::from_le_bytes(*bytes))).then_some(text)
    }
}
