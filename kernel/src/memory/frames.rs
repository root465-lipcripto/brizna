use crate::boot::{BootInfo, USABLE};

pub const PAGE: u64 = 4096;
const LIMIT: u64 = 4 * 1024 * 1024 * 1024;
const WORDS: usize = (LIMIT / PAGE / 64) as usize;

pub struct Frames {
    usable: [u64; WORDS],
    free: [u64; WORDS],
    hint: usize,
    total: usize,
    allocated: usize,
}

impl Frames {
    pub const fn new() -> Self {
        Self {
            usable: [0; WORDS],
            free: [0; WORDS],
            hint: 0,
            total: 0,
            allocated: 0,
        }
    }

    pub fn init(&mut self, boot: &BootInfo) {
        for entry in boot.entries().filter(|entry| entry.kind == USABLE) {
            let end = (entry.base + entry.length).min(LIMIT);
            for frame in (entry.base / PAGE).max(1)..end / PAGE {
                let index = frame as usize;
                self.usable[index / 64] |= 1 << (index % 64);
                self.total += 1;
            }
        }
        self.free.copy_from_slice(&self.usable);
        assert!(self.total > 0, "no supported RAM below 4 GiB");
    }

    pub fn allocate(&mut self) -> Option<u64> {
        let distance = self.free[self.hint..].iter().position(|&word| word != 0)?;
        let word = self.hint + distance;
        let bit = self.free[word].trailing_zeros();
        self.free[word] &= !(1 << bit);
        self.hint = word;
        self.allocated += 1;
        Some((word as u64 * 64 + u64::from(bit)) * PAGE)
    }

    pub fn release(&mut self, physical: u64) -> bool {
        if !physical.is_multiple_of(PAGE) || physical >= LIMIT {
            return false;
        }
        let index = (physical / PAGE) as usize;
        let (word, bit) = (index / 64, 1u64 << (index % 64));
        if self.usable[word] & bit == 0 || self.free[word] & bit != 0 {
            return false;
        }
        self.free[word] |= bit;
        self.hint = self.hint.min(word);
        self.allocated -= 1;
        true
    }

    pub fn stats(&self) -> (usize, usize) {
        (self.total, self.allocated)
    }

    #[cfg(feature = "guest-test")]
    pub fn verify(&mut self) {
        assert_eq!(self.allocated, 0);
        assert!(!self.release(0));
        assert!(!self.release(1));
        assert!(!self.release(LIMIT));
        let first = self.allocate().expect("initial frame");
        let second = self.allocate().expect("second frame");
        assert!(first.is_multiple_of(PAGE) && second.is_multiple_of(PAGE) && first < second);
        assert!(self.release(first));
        assert!(!self.release(first));
        assert_eq!(self.allocate(), Some(first));
        let mut previous = second;
        while let Some(frame) = self.allocate() {
            assert!(frame > previous, "allocated frames must be unique");
            previous = frame;
        }
        assert_eq!(self.allocated, self.total);
        // A successful release for each allocation also corroborates that it
        // belonged to a usable range. Reserved frames must remain rejected.
        for index in 0..WORDS {
            let mut mask = self.usable[index];
            while mask != 0 {
                let bit = mask.trailing_zeros();
                let frame = (index as u64 * 64 + u64::from(bit)) * PAGE;
                assert!(self.release(frame));
                mask &= mask - 1;
            }
        }
        assert_eq!(self.allocated, 0);
        assert_eq!(self.allocate(), Some(first));
        assert!(self.release(first));
        crate::test_pass("memory.frames");
    }
}
