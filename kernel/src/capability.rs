use brizna_abi::{error, rights};

#[derive(Clone, Copy)]
pub enum Object {
    Endpoint(usize),
    Program(Program),
    Device(Device),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Device {
    Console,
    Disk,
}

#[derive(Clone, Copy)]
pub enum Program {
    Peer,
    Ramfs,
    Supervisor,
    Service,
    Heartbeat,
    Registry,
    RegistryCheck,
    Shell,
    Counter,
}

impl Program {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Peer => "peer",
            Self::Ramfs => "ramfs",
            Self::Supervisor => "supervisor",
            Self::Service => "service",
            Self::Heartbeat => "heartbeat",
            Self::Registry => "registry",
            Self::RegistryCheck => "registry-check",
            Self::Shell => "shell",
            Self::Counter => "counter",
        }
    }
}

#[derive(Clone, Copy)]
pub struct Capability {
    pub object: Object,
    pub rights: u64,
}

impl Capability {
    pub fn with_right(self, right: u64) -> Result<Self, i64> {
        if self.rights & right == right {
            Ok(self)
        } else {
            Err(error::DENIED)
        }
    }

    pub fn attenuate(self, rights: u64) -> Result<Self, i64> {
        self.with_right(rights::DELEGATE)?;
        self.with_right(rights)?;
        if rights == 0 {
            return Err(error::INVALID);
        }
        Ok(Self {
            object: self.object,
            rights,
        })
    }

    pub fn endpoint(self) -> Result<usize, i64> {
        match self.object {
            Object::Endpoint(index) => Ok(index),
            _ => Err(error::WRONG_TYPE),
        }
    }

    pub fn device(self, device: Device, right: u64) -> Result<(), i64> {
        if !matches!(self.object, Object::Device(actual) if actual == device) {
            return Err(error::WRONG_TYPE);
        }
        self.with_right(right).map(drop)
    }

    pub fn program(self) -> Result<Program, i64> {
        match self.object {
            Object::Program(program) => Ok(program),
            _ => Err(error::WRONG_TYPE),
        }
    }
}

const SLOTS: usize = 24;

pub struct Table([Option<(u64, Capability)>; SLOTS]);

impl Table {
    pub const fn new() -> Self {
        Self([None; SLOTS])
    }

    pub fn get(&self, handle: u64) -> Result<Capability, i64> {
        self.0
            .iter()
            .flatten()
            .find(|&&(identity, _)| identity == handle)
            .map(|&(_, capability)| capability)
            .ok_or(error::INVALID_HANDLE)
    }

    pub fn free_slot(&mut self) -> Result<&mut Option<(u64, Capability)>, i64> {
        self.0
            .iter_mut()
            .find(|slot| slot.is_none())
            .ok_or(error::NO_MEMORY)
    }

    pub fn remove(&mut self, handle: u64) -> Result<Capability, i64> {
        self.0
            .iter_mut()
            .find(|slot| slot.is_some_and(|(identity, _)| identity == handle))
            .and_then(Option::take)
            .map(|(_, capability)| capability)
            .ok_or(error::INVALID_HANDLE)
    }

    pub fn drain(self) -> impl Iterator<Item = Capability> {
        self.0
            .into_iter()
            .flatten()
            .map(|(_, capability)| capability)
    }
}
