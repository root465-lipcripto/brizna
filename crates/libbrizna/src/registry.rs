//! User-space transport shared by the two registry clients.

use crate::{
    abi::{Message, error, registry as protocol},
    clock, receive_for, send,
};

pub struct Connection {
    request: u64,
    reply: u64,
}

impl Connection {
    pub const fn new(request: u64, reply: u64) -> Self {
        Self { request, reply }
    }

    pub fn request(&self, token: u64, op: u64, parameter: u64, value: u64) -> Result<(), i64> {
        if token & !protocol::TOKEN_MASK != 0 || op > 0xff || parameter > 0xff_ffff {
            return Err(error::INVALID);
        }
        send(self.request, token | (parameter << 8) | op, value)
    }

    pub fn reply(&self, token: u64) -> Result<Message, i64> {
        correlated(self.reply, token, 32)
    }
}

pub fn correlated(endpoint: u64, token: u64, ticks: u64) -> Result<Message, i64> {
    let deadline = clock().saturating_add(ticks);
    loop {
        let remaining = deadline.saturating_sub(clock());
        let message = receive_for(endpoint, remaining)?;
        if message.tag & protocol::TOKEN_MASK == token {
            return Ok(message);
        }
        if remaining == 0 {
            return Err(error::TIMED_OUT);
        }
    }
}
