use core::alloc::Layout;

const BLOCK: usize = 64;
pub const SIZE: usize = 64 * 1024;
const BLOCKS: usize = SIZE / BLOCK;

pub struct Heap {
    base: usize,
    used: [u64; BLOCKS / 64],
    blocks_used: usize,
}

pub struct Allocation {
    start: usize,
    count: usize,
    pub address: usize,
}

impl Heap {
    pub fn new(base: u64) -> Self {
        assert_eq!(base as usize % SIZE, 0);
        Self {
            base: base as usize,
            used: [0; BLOCKS / 64],
            blocks_used: 0,
        }
    }

    pub fn allocate(&mut self, layout: Layout) -> Option<Allocation> {
        if layout.align() > SIZE {
            return None;
        }
        let count = layout.size().max(1).div_ceil(BLOCK);
        let alignment = layout.align().max(BLOCK) / BLOCK;
        let limit = BLOCKS.checked_sub(count)?;
        for start in (0..=limit).step_by(alignment) {
            let indices = start..start + count;
            if indices
                .clone()
                .any(|i| self.used[i / 64] & (1 << (i % 64)) != 0)
            {
                continue;
            }
            for i in indices {
                self.used[i / 64] |= 1 << (i % 64);
            }
            self.blocks_used += count;
            return Some(Allocation {
                start,
                count,
                address: self.base + start * BLOCK,
            });
        }
        None
    }

    pub fn free(&mut self, allocation: Allocation) {
        assert!(allocation.address == self.base + allocation.start * BLOCK);
        for i in allocation.start..allocation.start + allocation.count {
            assert_ne!(self.used[i / 64] & (1 << (i % 64)), 0);
            self.used[i / 64] &= !(1 << (i % 64));
        }
        self.blocks_used -= allocation.count;
    }

    pub fn probe(&mut self) {
        let allocation = self
            .allocate(Layout::from_size_align(1, 1).unwrap())
            .expect("boot heap");
        // SAFETY: this live allocation lies in Brizna's writable heap mapping.
        unsafe {
            let byte = allocation.address as *mut u8;
            byte.write_volatile(0xa5);
            assert_eq!(byte.read_volatile(), 0xa5);
        }
        self.free(allocation);
    }

    #[cfg(feature = "guest-test")]
    pub fn verify(&mut self) {
        let small = Layout::from_size_align(65, 128).unwrap();
        let full = Layout::from_size_align(SIZE, SIZE).unwrap();
        for _ in 0..32 {
            let first = self.allocate(small).unwrap();
            let middle = self.allocate(small).unwrap();
            assert_eq!(first.address % 128, 0);
            assert!(middle.address >= first.address + 65);
            let first_address = first.address;
            self.free(first);
            assert!(
                self.allocate(full).is_none(),
                "fragmented heap cannot fit full span"
            );
            let replacement = self.allocate(small).unwrap();
            assert_eq!(replacement.address, first_address);
            self.free(middle);
            self.free(replacement);
            let full_span = self.allocate(full).unwrap();
            assert!(self.allocate(small).is_none());
            self.free(full_span);
            assert_eq!(self.blocks_used, 0);
        }
        crate::test_pass("memory.heap");
    }
}
