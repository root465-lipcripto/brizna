use libbrizna::{
    abi::{
        error,
        registry::key_name,
        storage::{FILES, SECTOR_BYTES},
    },
    block_read, block_write,
};

const MAGIC: &[u8; 8] = b"BRIZFS01";
const HEADER: usize = 32;
const CHECKSUM: usize = SECTOR_BYTES - 4;
pub const MAX_DATA: usize = CHECKSUM - HEADER;
const FILE: u8 = 1;
const DELETED: u8 = 2;

pub struct Store(pub u64);

pub struct Record {
    sector: usize,
    bytes: [u8; SECTOR_BYTES],
}

#[derive(Debug, Clone, Copy)]
pub enum Error {
    Disk(i64),
    Corrupt,
    Missing,
    Full,
    Limit,
}

impl Error {
    pub fn text(self) -> &'static str {
        match self {
            Self::Disk(error::NO_DEVICE) => "storage unavailable",
            Self::Disk(_) => "storage I/O failed",
            Self::Corrupt => "no valid copy of a storage record",
            Self::Missing => "file not found",
            Self::Full => "store is full",
            Self::Limit => "file exceeds storage limits",
        }
    }
}

impl Record {
    fn word(&self, offset: usize) -> u64 {
        u64::from_le_bytes(self.bytes[offset..offset + 8].try_into().unwrap())
    }

    fn generation(&self) -> u64 {
        self.word(8)
    }

    pub fn key(&self) -> u64 {
        self.word(16)
    }

    fn length(&self) -> usize {
        u16::from_le_bytes(self.bytes[24..26].try_into().unwrap()) as usize
    }

    fn file(&self) -> bool {
        self.bytes[26] == FILE
    }

    pub fn data(&self) -> &[u8] {
        &self.bytes[HEADER..HEADER + self.length()]
    }

    fn valid(&self) -> bool {
        let crc = u32::from_le_bytes(self.bytes[CHECKSUM..].try_into().unwrap());
        self.bytes[..8] == *MAGIC
            && self.generation() != 0
            && key_name(&self.key().to_le_bytes()).is_some()
            && self.length() <= MAX_DATA
            && (self.file() || self.bytes[26] == DELETED && self.length() == 0)
            && self.bytes[27..HEADER].iter().all(|&byte| byte == 0)
            && crc == checksum(&self.bytes[..CHECKSUM])
    }
}

impl Store {
    fn slot(&self, index: usize) -> Result<Option<Record>, Error> {
        let mut winner: Option<Record> = None;
        let mut corrupt = false;
        for sector in 2 * index..2 * index + 2 {
            let mut bytes = [0; SECTOR_BYTES];
            block_read(self.0, sector as u64, &mut bytes).map_err(Error::Disk)?;
            if bytes.iter().all(|&byte| byte == 0) {
                continue;
            }
            let candidate = Record { sector, bytes };
            if !candidate.valid() {
                corrupt = true;
            } else if winner
                .as_ref()
                .is_none_or(|saved| saved.generation() < candidate.generation())
            {
                winner = Some(candidate);
            }
        }
        if winner.is_none() && corrupt {
            Err(Error::Corrupt)
        } else {
            Ok(winner)
        }
    }

    pub fn list(&self, mut visit: impl FnMut(u64)) -> Result<(), Error> {
        for index in 0..FILES {
            if let Some(record) = self.slot(index)?.filter(Record::file) {
                visit(record.key());
            }
        }
        Ok(())
    }

    pub fn read(&self, key: u64) -> Result<Record, Error> {
        for index in 0..FILES {
            if let Some(record) = self
                .slot(index)?
                .filter(|record| record.file() && record.key() == key)
            {
                return Ok(record);
            }
        }
        Err(Error::Missing)
    }

    pub fn commit(&self, key: u64, data: Option<&[u8]>) -> Result<(), Error> {
        if data.is_some_and(|bytes| bytes.len() > MAX_DATA) {
            return Err(Error::Limit);
        }
        let mut vacant = None;
        let mut target = None;
        for index in 0..FILES {
            let current = self.slot(index)?;
            match current {
                Some(record) if record.file() && record.key() == key => {
                    target = Some((record.sector ^ 1, record.generation()));
                    break;
                }
                other if vacant.is_none() && other.as_ref().is_none_or(|record| !record.file()) => {
                    vacant = Some(other.map_or((index * 2, 0), |record| {
                        (record.sector ^ 1, record.generation())
                    }));
                }
                _ => {}
            }
        }
        let (sector, generation) = match (target, data) {
            (Some(existing), _) => existing,
            (None, Some(_)) => vacant.ok_or(Error::Full)?,
            (None, None) => return Err(Error::Missing),
        };
        let generation = generation.checked_add(1).ok_or(Error::Limit)?;
        let mut bytes = [0; SECTOR_BYTES];
        bytes[..8].copy_from_slice(MAGIC);
        bytes[8..16].copy_from_slice(&generation.to_le_bytes());
        bytes[16..24].copy_from_slice(&key.to_le_bytes());
        if let Some(data) = data {
            bytes[24..26].copy_from_slice(&(data.len() as u16).to_le_bytes());
            bytes[26] = FILE;
            bytes[HEADER..HEADER + data.len()].copy_from_slice(data);
        } else {
            bytes[26] = DELETED;
        }
        let crc = checksum(&bytes[..CHECKSUM]);
        bytes[CHECKSUM..].copy_from_slice(&crc.to_le_bytes());
        block_write(self.0, sector as u64, &bytes).map_err(Error::Disk)
    }
}

fn checksum(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320 & (0u32.wrapping_sub(crc & 1)));
        }
    }
    !crc
}
