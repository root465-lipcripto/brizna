// The QEMU pc machine exposes an i440FX/PIIX compatibility-mode IDE channel.
use crate::arch::{in8, out8};
use brizna_abi::storage::{SECTOR_BYTES, SECTORS};
use core::arch::asm;

const DATA: u16 = 0x1f0;
const COUNT: u16 = 0x1f2;
const LBA_LOW: u16 = 0x1f3;
const LBA_MID: u16 = 0x1f4;
const LBA_HIGH: u16 = 0x1f5;
const DRIVE: u16 = 0x1f6;
const STATUS: u16 = 0x1f7;
const CONTROL: u16 = 0x3f6;
const BSY: u8 = 0x80;
const DRQ: u8 = 0x08;
const ERROR: u8 = 0x21;
const LIMIT: usize = 100_000;

pub struct Disk;

impl Disk {
    pub fn probe() -> Option<Self> {
        out8(CONTROL, 2); // nIEN, the driver polls instead of using IRQ14.
        out8(DRIVE, 0xa0);
        delay();
        out8(COUNT, 0);
        for port in LBA_LOW..=LBA_HIGH {
            out8(port, 0);
        }
        out8(STATUS, 0xec); // IDENTIFY DEVICE, never IDENTIFY PACKET DEVICE
        delay();
        wait(true).ok()?;
        if in8(LBA_MID) != 0 || in8(LBA_HIGH) != 0 {
            return None;
        }
        let identity: [u16; 256] = core::array::from_fn(|_| read_word());
        wait(false).ok()?;
        let sectors = u32::from(identity[60]) | (u32::from(identity[61]) << 16);
        let large_logical_sector = (identity[106] & 0xd000) == 0x5000;
        (identity[49] & (1 << 9) != 0 && sectors >= SECTORS as u32 && !large_logical_sector)
            .then_some(Self)
    }

    fn issue(&self, sector: u64, command: u8) -> Result<(), ()> {
        if sector >= SECTORS {
            return Err(());
        }
        wait(false)?;
        out8(DRIVE, 0xe0 | ((sector >> 24) as u8 & 0x0f));
        delay();
        out8(COUNT, 1);
        out8(LBA_LOW, sector as u8);
        out8(LBA_MID, (sector >> 8) as u8);
        out8(LBA_HIGH, (sector >> 16) as u8);
        out8(STATUS, command);
        delay();
        wait(true)
    }

    pub fn read(&self, sector: u64, buffer: &mut [u8; SECTOR_BYTES]) -> Result<(), ()> {
        self.issue(sector, 0x20)?;
        for chunk in buffer.chunks_exact_mut(2) {
            chunk.copy_from_slice(&read_word().to_le_bytes());
        }
        delay();
        wait(false)
    }

    pub fn write(&self, sector: u64, buffer: &[u8; SECTOR_BYTES]) -> Result<(), ()> {
        self.issue(sector, 0x30)?;
        for chunk in buffer.chunks_exact(2) {
            write_word(u16::from_le_bytes([chunk[0], chunk[1]]));
        }
        delay();
        wait(false)?;
        out8(STATUS, 0xe7); // FLUSH CACHE before acknowledging a commit.
        delay();
        wait(false)
    }
}

fn delay() {
    for _ in 0..4 {
        let _ = in8(CONTROL);
    }
}

fn wait(data_requested: bool) -> Result<(), ()> {
    for _ in 0..LIMIT {
        let status = in8(STATUS);
        if status == 0 || status == 0xff {
            return Err(());
        }
        if status & BSY == 0 {
            if status & ERROR != 0 {
                return Err(());
            }
            if (status & DRQ != 0) == data_requested {
                return Ok(());
            }
        }
    }
    Err(())
}

fn read_word() -> u16 {
    let word;
    // SAFETY: data transfers occur in Ring 0, after ATA asserted DRQ.
    unsafe {
        asm!("in ax, dx", in("dx") DATA, out("ax") word, options(nomem, nostack, preserves_flags))
    };
    word
}

fn write_word(word: u16) {
    // SAFETY: data transfers occur in Ring 0, after ATA asserted DRQ.
    unsafe {
        asm!("out dx, ax", in("dx") DATA, in("ax") word, options(nomem, nostack, preserves_flags))
    };
}
