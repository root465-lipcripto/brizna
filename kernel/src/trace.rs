const LIMIT: usize = 384;

#[derive(Clone, Copy)]
pub enum Event {
    Boot,
    Spawn,
    Exit,
    Fault,
    Switch,
    Send,
    Receive,
    Wake,
    Notify,
    Reject,
}

impl Event {
    fn name(self) -> &'static str {
        match self {
            Self::Boot => "boot",
            Self::Spawn => "spawn",
            Self::Exit => "exit",
            Self::Fault => "fault",
            Self::Switch => "switch",
            Self::Send => "send",
            Self::Receive => "receive",
            Self::Wake => "wake",
            Self::Notify => "notify",
            Self::Reject => "reject",
        }
    }
}

#[derive(Clone, Copy)]
struct Record {
    tick: u64,
    event: Event,
    pid: u64,
    value: u64,
}

pub struct Trace {
    records: [Record; LIMIT],
    next: usize,
}

impl Trace {
    pub const fn new() -> Self {
        Self {
            records: [Record {
                tick: 0,
                event: Event::Boot,
                pid: 0,
                value: 0,
            }; LIMIT],
            next: 0,
        }
    }

    pub fn push(&mut self, tick: u64, event: Event, pid: u64, value: u64) {
        self.records[self.next % LIMIT] = Record {
            tick,
            event,
            pid,
            value,
        };
        self.next += 1;
    }

    pub fn export(&self) {
        let first = self.next.saturating_sub(LIMIT);
        for index in first..self.next {
            let record = self.records[index % LIMIT];
            crate::log!(
                "TRACE {} {} {} {} {}",
                index + 1,
                record.tick,
                record.event.name(),
                record.pid,
                record.value
            );
        }
        crate::log!("TRACE SUMMARY {} {}", self.next - first, first);
    }
}
