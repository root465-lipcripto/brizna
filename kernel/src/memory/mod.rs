mod frames;
mod heap;

use core::{
    arch::asm,
    ptr::{addr_of_mut, copy_nonoverlapping, write_bytes},
};

use crate::{arch, boot::BootInfo};
use frames::Frames;

pub use frames::PAGE;
const PRESENT: u64 = 1;
const WRITE: u64 = 1 << 1;
const USER: u64 = 1 << 2;
const HUGE: u64 = 1 << 7;
const NO_EXEC: u64 = 1 << 63;
const ADDRESS: u64 = 0x000f_ffff_ffff_f000;
const USER_END: u64 = 0x0000_8000_0000_0000;
const KERNEL_HEAP: u64 = 0xffff_fe00_0000_0000;
const STACK_REGION: u64 = KERNEL_HEAP + 0x20_0000;
const KERNEL_STACK_PAGES: u64 = 8;

static mut FRAME_STATE: Frames = Frames::new();

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Address,
    Permission,
    Occupied,
    Unmapped,
    Exhausted,
}

pub enum LoadError {
    Elf(brizna_elf::Error),
    Memory(Error),
}

impl core::fmt::Debug for LoadError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Elf(error) => f.debug_tuple("ELF").field(error).finish(),
            Self::Memory(error) => f.debug_tuple("memory").field(error).finish(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    Read,
    Write,
    Execute,
}

impl Access {
    fn flags(self) -> u64 {
        match self {
            Self::Read => NO_EXEC,
            Self::Write => WRITE | NO_EXEC,
            Self::Execute => 0,
        }
    }
}

#[derive(Debug)]
pub struct AddressSpace {
    root: u64,
}

pub struct Memory {
    frames: &'static mut Frames,
    direct_map: u64,
    kernel_root: u64,
}

impl Memory {
    pub fn init(boot: &BootInfo) -> Self {
        arch::enable_page_protection();
        // SAFETY: init is reached once on the boot CPU, with maskable interrupts
        // off. Memory is the sole owner of this static allocator state.
        let frames = unsafe { &mut *addr_of_mut!(FRAME_STATE) };
        frames.init(boot);
        #[cfg(feature = "guest-test")]
        frames.verify();
        let mut memory = Self {
            frames,
            direct_map: boot.direct_map,
            kernel_root: current_root(),
        };
        let heap_index = indices(KERNEL_HEAP)[0];
        assert_eq!(
            memory.load(memory.kernel_root, heap_index),
            0,
            "kernel heap slot occupied"
        );
        let mut heap = memory.init_heap();
        heap.probe();
        #[cfg(feature = "guest-test")]
        heap.verify();
        memory.probe_spaces();
        let (total, used) = memory.frames.stats();
        crate::log!(
            "MEMORY frames total={} allocated={} heap_bytes={}",
            total,
            used,
            heap::SIZE
        );
        memory
    }

    fn init_heap(&mut self) -> heap::Heap {
        for offset in (0..heap::SIZE).step_by(PAGE as usize) {
            let address = KERNEL_HEAP + offset as u64;
            let frame = self.zero_page().expect("heap frame");
            self.insert(
                self.kernel_root,
                address,
                frame | Access::Write.flags(),
                false,
            )
            .expect("supervisor heap mapping");
        }
        heap::Heap::new(KERNEL_HEAP)
    }

    pub fn map_device(&mut self, physical: u64) -> Result<usize, Error> {
        if physical == 0 || physical & !ADDRESS != 0 {
            return Err(Error::Address);
        }
        let address = KERNEL_HEAP + heap::SIZE as u64;
        // PAT index 3 uses uncacheable memory with Limine's boot PAT.
        let uncached = (1 << 3) | (1 << 4);
        self.insert(
            self.kernel_root,
            address,
            physical | Access::Write.flags() | uncached,
            false,
        )?;
        Ok(address as usize)
    }

    pub fn init_stack(&mut self, slot: usize) -> u64 {
        let guard = STACK_REGION + slot as u64 * (KERNEL_STACK_PAGES + 2) * PAGE;
        let bottom = guard + PAGE;
        let top = bottom + KERNEL_STACK_PAGES * PAGE;
        for address in (bottom..top).step_by(PAGE as usize) {
            let frame = self.zero_page().expect("kernel stack frame");
            self.insert(
                self.kernel_root,
                address,
                frame | Access::Write.flags(),
                false,
            )
            .expect("kernel stack mapping");
        }
        assert_eq!(self.kernel_stack_leaf(guard) & PRESENT, 0);
        assert_eq!(self.kernel_stack_leaf(top) & PRESENT, 0);
        for address in (bottom..top).step_by(PAGE as usize) {
            assert_eq!(
                self.kernel_stack_leaf(address) & (PRESENT | USER | WRITE | NO_EXEC),
                PRESENT | WRITE | NO_EXEC,
            );
        }
        top
    }

    fn kernel_stack_leaf(&self, address: u64) -> u64 {
        let slots = indices(address);
        let mut current = self.kernel_root;
        for slot in &slots[..3] {
            let entry = self.load(current, *slot);
            assert_eq!(entry & (PRESENT | USER | HUGE), PRESENT);
            current = entry & ADDRESS;
        }
        self.load(current, slots[3])
    }

    fn table(&self, physical: u64) -> *mut u64 {
        (self.direct_map + physical) as *mut u64
    }

    fn load(&self, physical: u64, index: usize) -> u64 {
        assert!(index < 512);
        // SAFETY: caller supplies a mapped live page-table frame. An aligned
        // volatile read observes hardware updates to accessed and dirty bits.
        unsafe { self.table(physical).add(index).read_volatile() }
    }

    fn store(&self, physical: u64, index: usize, value: u64) {
        assert!(index < 512);
        // SAFETY: caller supplies a live table owned by Brizna or the unique
        // top-level Limine entry reserved for Brizna's kernel heap.
        unsafe { self.table(physical).add(index).write_volatile(value) }
    }

    fn zero_page(&mut self) -> Result<u64, Error> {
        let frame = self.frames.allocate().ok_or(Error::Exhausted)?;
        // SAFETY: the unique physical frame is writable through the retained HHDM.
        unsafe { write_bytes(self.table(frame).cast::<u8>(), 0, PAGE as usize) };
        Ok(frame)
    }

    fn release(&mut self, frame: u64) {
        assert!(
            self.frames.release(frame),
            "attempt to release an unowned frame"
        );
    }

    pub fn create_space(&mut self) -> Result<AddressSpace, Error> {
        let root = self.zero_page()?;
        // SAFETY: both roots are live and distinct. Copying only the upper half
        // leaves inherited kernel branches shared and does not copy user pages.
        unsafe {
            copy_nonoverlapping(
                self.table(self.kernel_root).add(256),
                self.table(root).add(256),
                256,
            )
        };
        for slot in 256..512 {
            let entry = self.load(root, slot);
            self.store(root, slot, entry & !USER);
        }
        Ok(AddressSpace { root })
    }

    fn insert(&mut self, root: u64, address: u64, entry: u64, user: bool) -> Result<(), Error> {
        let slots = indices(address);
        let mut current = root;
        let mut created = [None; 3];
        for (level, slot) in slots[..3].iter().copied().enumerate() {
            let value = self.load(current, slot);
            if value & PRESENT != 0 {
                assert_eq!(value & HUGE, 0, "owned branch has a huge page");
                current = value & ADDRESS;
                continue;
            }
            let table = match self.zero_page() {
                Ok(table) => table,
                Err(error) => {
                    for (parent, slot, frame) in created.into_iter().rev().flatten() {
                        self.store(parent, slot, 0);
                        self.release(frame);
                    }
                    return Err(error);
                }
            };
            created[level] = Some((current, slot, table));
            let flags = PRESENT | WRITE | if user { USER } else { 0 };
            self.store(current, slot, table | flags);
            current = table;
        }
        let last = slots[3];
        if self.load(current, last) & PRESENT != 0 {
            return Err(Error::Occupied);
        }
        self.store(current, last, entry | PRESENT | if user { USER } else { 0 });
        invalidate(root, address);
        Ok(())
    }

    pub fn map(&mut self, space: &AddressSpace, address: u64, access: Access) -> Result<(), Error> {
        Self::user_page(address)?;
        let frame = self.zero_page()?;
        if let Err(error) = self.insert(space.root, address, frame | access.flags(), true) {
            self.release(frame);
            return Err(error);
        }
        Ok(())
    }

    fn user_page(address: u64) -> Result<(), Error> {
        if (PAGE..USER_END).contains(&address) && address.is_multiple_of(PAGE) {
            Ok(())
        } else {
            Err(Error::Address)
        }
    }

    fn walk(&self, space: &AddressSpace, address: u64) -> Result<[u64; 4], Error> {
        Self::user_page(address & !(PAGE - 1))?;
        let mut tables = [space.root; 4];
        let slots = indices(address);
        for level in 0..3 {
            let entry = self.load(tables[level], slots[level]);
            if entry & (PRESENT | USER) != (PRESENT | USER) || entry & HUGE != 0 {
                return Err(Error::Unmapped);
            }
            tables[level + 1] = entry & ADDRESS;
        }
        Ok(tables)
    }

    pub fn translate(
        &self,
        space: &AddressSpace,
        address: u64,
        access: Access,
    ) -> Result<u64, Error> {
        let tables = self.walk(space, address)?;
        let entry = self.load(tables[3], indices(address)[3]);
        if entry & (PRESENT | USER) != (PRESENT | USER) {
            return Err(Error::Unmapped);
        }
        if (access == Access::Write && entry & WRITE == 0)
            || (access == Access::Execute && entry & NO_EXEC != 0)
        {
            return Err(Error::Permission);
        }
        Ok((entry & ADDRESS) + (address & (PAGE - 1)))
    }

    pub fn protect(&self, space: &AddressSpace, page: u64, access: Access) -> Result<(), Error> {
        Self::user_page(page)?;
        let table = self.walk(space, page)?[3];
        let slot = indices(page)[3];
        let old = self.load(table, slot);
        if old & PRESENT == 0 {
            return Err(Error::Unmapped);
        }
        self.store(table, slot, (old & !(WRITE | NO_EXEC)) | access.flags());
        invalidate(space.root, page);
        Ok(())
    }

    pub fn unmap(&mut self, space: &AddressSpace, address: u64) -> Result<(), Error> {
        Self::user_page(address)?;
        let tables = self.walk(space, address)?;
        let slots = indices(address);
        let entry = self.load(tables[3], slots[3]);
        if entry & PRESENT == 0 {
            return Err(Error::Unmapped);
        }
        self.store(tables[3], slots[3], 0);
        invalidate(space.root, address);
        self.release(entry & ADDRESS);
        for level in (1..=3).rev() {
            if (0..512).any(|slot| self.load(tables[level], slot) & PRESENT != 0) {
                break;
            }
            self.store(tables[level - 1], slots[level - 1], 0);
            self.release(tables[level]);
        }
        Ok(())
    }

    pub fn destroy_space(&mut self, space: AddressSpace) {
        assert_ne!(current_root(), space.root, "cannot destroy an active CR3");
        self.destroy_branch(space.root, 3, 256);
    }

    fn destroy_branch(&mut self, frame: u64, level: usize, entries: usize) {
        if level == 0 {
            for slot in 0..entries {
                let page = self.load(frame, slot);
                if page & PRESENT != 0 {
                    self.release(page & ADDRESS);
                }
            }
        } else {
            for slot in 0..entries {
                let table = self.load(frame, slot);
                if table & PRESENT != 0 {
                    self.destroy_branch(table & ADDRESS, level - 1, 512);
                }
            }
        }
        self.release(frame);
    }

    pub fn activate(&self, space: Option<&AddressSpace>) {
        let root = space.map_or(self.kernel_root, |space| space.root);
        if current_root() != root {
            // SAFETY: every managed root permanently maps the live kernel and stack.
            unsafe { switch_root(root) };
        }
    }

    pub fn stats(&self) -> (usize, usize) {
        self.frames.stats()
    }

    pub fn load_image(&mut self, bytes: &[u8]) -> Result<(AddressSpace, u64), LoadError> {
        let image = brizna_elf::Image::parse(bytes).map_err(LoadError::Elf)?;
        let space = self.create_space().map_err(LoadError::Memory)?;
        let result = (|| {
            use brizna_elf::Protection;
            for segment in image.segments() {
                let access = match segment.protection {
                    Protection::Read => Access::Read,
                    Protection::Write => Access::Write,
                    Protection::Execute => Access::Execute,
                };
                for page in (segment.base..segment.end).step_by(PAGE as usize) {
                    self.map(&space, page, access)?;
                }
                // Initial data is written through the HHDM while this root is
                // inactive. The user mapping already has its final permissions.
                for (index, chunk) in segment.bytes.chunks(PAGE as usize).enumerate() {
                    let address = segment.base + index as u64 * PAGE;
                    let physical = self.translate(&space, address, Access::Read)?;
                    // SAFETY: the map owns this fresh page. ELF bounds ensure that
                    // this chunk fits and its source is a distinct retained module.
                    unsafe {
                        copy_nonoverlapping(
                            chunk.as_ptr(),
                            self.table(physical).cast(),
                            chunk.len(),
                        )
                    };
                }
            }
            use brizna_abi::{STACK_PAGES, STACK_TOP};
            for page in (STACK_TOP - STACK_PAGES * PAGE..STACK_TOP).step_by(PAGE as usize) {
                self.map(&space, page, Access::Write)?;
            }
            Ok::<(), Error>(())
        })();
        if let Err(error) = result {
            self.destroy_space(space);
            return Err(LoadError::Memory(error));
        }
        Ok((space, image.entry))
    }

    pub fn copy_from_user(
        &self,
        space: &AddressSpace,
        address: u64,
        output: &mut [u8],
    ) -> Result<(), Error> {
        self.copy_user(
            space,
            address,
            output.len(),
            Access::Read,
            |physical, offset, len| {
                // SAFETY: the checked user frame is mapped in the HHDM, and
                // the kernel output is distinct and large enough for this chunk.
                unsafe {
                    copy_nonoverlapping(
                        self.table(physical).cast(),
                        output.as_mut_ptr().add(offset),
                        len,
                    )
                };
            },
        )
    }

    pub fn check_user_write(
        &self,
        space: &AddressSpace,
        address: u64,
        length: usize,
    ) -> Result<(), Error> {
        self.copy_user(space, address, length, Access::Write, |_, _, _| {})
    }

    pub fn copy_to_user(
        &self,
        space: &AddressSpace,
        address: u64,
        bytes: &[u8],
    ) -> Result<(), Error> {
        // With one CPU and immutable user mappings during dispatch the complete
        // check prevents a partially written message on a bad second page.
        self.check_user_write(space, address, bytes.len())?;
        self.copy_user(
            space,
            address,
            bytes.len(),
            Access::Write,
            |physical, offset, len| {
                // SAFETY: this owned user frame and kernel source are distinct.
                unsafe {
                    copy_nonoverlapping(
                        bytes.as_ptr().add(offset),
                        self.table(physical).cast(),
                        len,
                    )
                };
            },
        )
    }

    fn copy_user(
        &self,
        space: &AddressSpace,
        address: u64,
        length: usize,
        access: Access,
        mut copy: impl FnMut(u64, usize, usize),
    ) -> Result<(), Error> {
        if length == 0 {
            return Ok(());
        }
        let end = address.checked_add(length as u64).ok_or(Error::Address)?;
        if address < PAGE || end > USER_END {
            return Err(Error::Address);
        }
        let mut offset = 0;
        while offset < length {
            let virtual_address = address + offset as u64;
            let physical = self.translate(space, virtual_address, access)?;
            let chunk = ((PAGE - virtual_address % PAGE) as usize).min(length - offset);
            copy(physical, offset, chunk);
            offset += chunk;
        }
        Ok(())
    }

    fn probe_spaces(&mut self) {
        let before = self.frames.stats();
        let first = self.create_space().expect("first address space");
        let second = self.create_space().expect("second address space");
        let page = 0x400000;
        assert_eq!(
            self.map(&first, page + 1, Access::Write),
            Err(Error::Address)
        );
        assert_eq!(
            self.map(&first, KERNEL_HEAP, Access::Write),
            Err(Error::Address)
        );
        self.map(&first, page, Access::Write)
            .expect("first private mapping");
        assert_eq!(self.map(&first, page, Access::Read), Err(Error::Occupied));
        assert_eq!(
            self.translate(&first, page, Access::Execute),
            Err(Error::Permission)
        );
        assert_eq!(
            self.translate(&second, page, Access::Read),
            Err(Error::Unmapped)
        );
        self.map(&second, page, Access::Write)
            .expect("second private mapping");
        self.map(&second, page + PAGE, Access::Read)
            .expect("read-only neighbor");
        let first_frame = self.translate(&first, page, Access::Write).unwrap();
        let second_frame = self.translate(&second, page, Access::Write).unwrap();
        assert_ne!(first_frame, second_frame);
        assert_eq!(
            self.translate(&second, page + PAGE, Access::Write),
            Err(Error::Permission)
        );

        // SAFETY: both roots inherit the current kernel code, data, stack and
        // direct map. Each maps this low address to a different writable frame.
        unsafe {
            switch_root(first.root);
            (page as *mut u64).write_volatile(0x6272_697a_6e61);
            switch_root(second.root);
            assert_eq!((page as *const u64).read_volatile(), 0);
            switch_root(first.root);
            assert_eq!((page as *const u64).read_volatile(), 0x6272_697a_6e61);
            switch_root(self.kernel_root);
        }
        self.protect(&first, page, Access::Execute).unwrap();
        assert!(self.translate(&first, page, Access::Execute).is_ok());
        assert_eq!(
            self.translate(&first, page, Access::Write),
            Err(Error::Permission)
        );
        self.unmap(&first, page).unwrap();
        assert_eq!(
            self.translate(&first, page, Access::Read),
            Err(Error::Unmapped)
        );
        assert_eq!(self.unmap(&first, page), Err(Error::Unmapped));
        self.destroy_space(first);
        self.destroy_space(second);
        assert_eq!(self.frames.stats(), before);
        crate::test_pass("memory.paging");
    }
}

fn indices(address: u64) -> [usize; 4] {
    [39, 30, 21, 12].map(|shift| ((address >> shift) & 511) as usize)
}

fn current_root() -> u64 {
    let cr3: u64;
    // SAFETY: kernel runs in Ring 0.
    unsafe { asm!("mov {}, cr3", out(reg) cr3, options(nomem, nostack, preserves_flags)) };
    cr3 & ADDRESS
}

unsafe fn switch_root(root: u64) {
    // SAFETY: caller ensures the new root maps all live kernel state, including RSP.
    unsafe { asm!("mov cr3, {}", in(reg) root, options(nostack, preserves_flags)) };
}

fn invalidate(root: u64, address: u64) {
    if current_root() == root {
        // SAFETY: Ring 0, canonical address, PCID is disabled.
        unsafe { asm!("invlpg [{}]", in(reg) address, options(nostack, preserves_flags)) };
    }
}
