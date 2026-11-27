use brizna_abi::{Message, QUEUE_DEPTH, error};

const LIMIT: usize = 8;

struct Endpoint {
    owner: u64,
    closed: bool,
    refs: usize,
    queue: [Message; QUEUE_DEPTH],
    head: usize,
    len: usize,
}

pub struct Ipc {
    endpoints: [Option<Endpoint>; LIMIT],
    pub blocked: u64,
    pub woken: u64,
    pub sent: u64,
    pub rejected: u64,
}

impl Ipc {
    pub const fn new() -> Self {
        Self {
            endpoints: [const { None }; LIMIT],
            blocked: 0,
            woken: 0,
            sent: 0,
            rejected: 0,
        }
    }

    pub fn create(&mut self, owner: u64) -> Result<usize, i64> {
        let index = self
            .endpoints
            .iter()
            .position(Option::is_none)
            .ok_or(error::NO_MEMORY)?;
        self.endpoints[index] = Some(Endpoint {
            owner,
            closed: false,
            refs: 1,
            queue: [Message::default(); QUEUE_DEPTH],
            head: 0,
            len: 0,
        });
        Ok(index)
    }

    pub fn retain(&mut self, index: usize) {
        self.endpoints[index].as_mut().unwrap().refs += 1;
    }

    pub fn release(&mut self, index: usize) {
        let endpoint = self.endpoints[index].as_mut().unwrap();
        endpoint.refs -= 1;
        if endpoint.refs == 0 {
            self.endpoints[index] = None;
        }
    }

    pub fn close_owned(&mut self, owner: u64) -> [Option<usize>; LIMIT] {
        core::array::from_fn(|index| {
            let endpoint = self.endpoints[index].as_mut()?;
            if endpoint.owner == owner {
                endpoint.closed = true;
                endpoint.len = 0;
                Some(index)
            } else {
                None
            }
        })
    }

    pub fn empty(&self) -> bool {
        self.endpoints.iter().all(Option::is_none)
    }

    pub fn push(&mut self, index: usize, message: Message) -> Result<(), i64> {
        let endpoint = self.endpoints[index].as_mut().unwrap();
        if endpoint.closed {
            return Err(error::CLOSED);
        }
        if endpoint.len == QUEUE_DEPTH {
            return Err(error::AGAIN);
        }
        endpoint.queue[(endpoint.head + endpoint.len) % QUEUE_DEPTH] = message;
        endpoint.len += 1;
        self.sent += 1;
        Ok(())
    }

    pub fn front(&self, index: usize) -> Result<Message, i64> {
        let endpoint = self.endpoints[index].as_ref().unwrap();
        if endpoint.closed {
            return Err(error::CLOSED);
        }
        if endpoint.len == 0 {
            return Err(error::AGAIN);
        }
        Ok(endpoint.queue[endpoint.head])
    }

    pub fn pop(&mut self, index: usize) {
        let endpoint = self.endpoints[index].as_mut().unwrap();
        assert!(endpoint.len > 0);
        endpoint.head = (endpoint.head + 1) % QUEUE_DEPTH;
        endpoint.len -= 1;
    }
}
