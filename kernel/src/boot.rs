use core::{
    cell::UnsafeCell,
    ffi::CStr,
    ptr, slice,
    sync::atomic::{AtomicUsize, Ordering},
};

const COMMON: [u64; 2] = [0xc7b1_dd30_df4c_8b88, 0x0a82_e883_a194_f07b];
const REVISION: u64 = 6;
pub const USABLE: u64 = 0;

#[repr(C)]
struct Request<T, P = ()> {
    common: [u64; 2],
    id: [u64; 2],
    revision: u64,
    response: UnsafeCell<*const T>,
    parameters: P,
}

// SAFETY: the bootloader writes the response before transferring control.
// Rust reads it after handoff and never mutates it.
unsafe impl<T, P: Sync> Sync for Request<T, P> {}

impl<T, P> Request<T, P> {
    const fn new(id: [u64; 2], parameters: P) -> Self {
        Self {
            common: COMMON,
            id,
            revision: 0,
            response: UnsafeCell::new(ptr::null()),
            parameters,
        }
    }

    fn get(&self) -> Option<&T> {
        // SAFETY: the trusted bootloader fills this request using the response
        // layout for its ID. Bootloader-owned memory stays mapped and reserved.
        unsafe { self.response.get().read_volatile().as_ref() }
    }
}

#[repr(C)]
struct Base(UnsafeCell<[u64; 3]>);

// SAFETY: only the bootloader mutates this marker, before the kernel runs.
unsafe impl Sync for Base {}

#[repr(C)]
struct Value {
    revision: u64,
    value: u64,
}

#[repr(C)]
struct Array<T> {
    revision: u64,
    count: u64,
    entries: *const *const T,
}

impl<T> Array<T> {
    fn pointers(&self, limit: usize) -> &[*const T] {
        let count = usize::try_from(self.count).expect("bad Limine array count");
        assert!(count <= limit, "Limine array exceeds supported bound");
        if count == 0 {
            return &[];
        }
        assert!(
            !self.entries.is_null() && self.entries.is_aligned(),
            "invalid Limine array pointer"
        );
        // SAFETY: the returned array belongs to Limine and is retained for
        // the kernel's lifetime. Length and pointer shape were checked above.
        unsafe { slice::from_raw_parts(self.entries, count) }
    }
}

#[repr(C)]
pub struct Entry {
    pub base: u64,
    pub length: u64,
    pub kind: u64,
}

#[repr(C)]
struct Loader {
    revision: u64,
    name: *const core::ffi::c_char,
    version: *const core::ffi::c_char,
}

#[repr(C)]
struct File {
    revision: u64,
    address: *const u8,
    size: u64,
    path: *const core::ffi::c_char,
    name: *const core::ffi::c_char,
}

pub fn program(name: &str) -> &'static [u8] {
    let response = MODULES.get().expect("missing Limine module response");
    let mut result = None;
    for &module in response.pointers(64) {
        assert!(
            !module.is_null() && module.is_aligned(),
            "invalid module pointer"
        );
        // SAFETY: this is the retained prefix of a trusted Limine file descriptor.
        let module = unsafe { &*module };
        assert!(!module.name.is_null(), "module has no name");
        // SAFETY: the module string is retained, NUL-terminated boot data.
        if unsafe { CStr::from_ptr(module.name) }.to_bytes() == name.as_bytes() {
            let length = module.size as usize;
            assert!((1..=4 * 1024 * 1024).contains(&length) && !module.address.is_null());
            assert!(result.is_none(), "duplicate program {name}");
            // SAFETY: trusted Limine supplies this mapped, reserved module storage.
            result = Some(unsafe { slice::from_raw_parts(module.address, length) });
        }
    }
    result.unwrap_or_else(|| panic!("missing program {name}"))
}

#[repr(C)]
pub struct CpuInfo {
    processor_id: u32,
    lapic_id: u32,
    reserved: u64,
    entry: AtomicUsize,
    argument: AtomicUsize,
}

#[repr(C)]
struct Processors {
    revision: u64,
    flags: u32,
    bsp_lapic_id: u32,
    count: u64,
    entries: *const *const CpuInfo,
}

impl Processors {
    fn entries(&self) -> &[*const CpuInfo] {
        assert!(
            (1..=crate::smp::MAX_CPUS as u64).contains(&self.count),
            "unsupported CPU count"
        );
        assert!(!self.entries.is_null() && self.entries.is_aligned());
        // SAFETY: Limine's retained processor pointer array has the validated length.
        unsafe { slice::from_raw_parts(self.entries, self.count as usize) }
    }
}

pub fn cpu_count() -> usize {
    SMP.get()
        .expect("missing Limine MP response")
        .entries()
        .len()
}

pub fn start_processors(entry: extern "C" fn(*const CpuInfo) -> !) -> usize {
    let response = SMP.get().expect("missing Limine MP response");
    let entries = response.entries();
    let mut bsp = false;
    let mut next = 1;
    let mut ids = [0; crate::smp::MAX_CPUS];
    for (index, &pointer) in entries.iter().enumerate() {
        assert!(!pointer.is_null() && pointer.is_aligned());
        // SAFETY: Limine owns these descriptors for the duration of the boot.
        let info = unsafe { &*pointer };
        assert!(!ids[..index].contains(&info.lapic_id), "duplicate LAPIC ID");
        ids[index] = info.lapic_id;
        if info.lapic_id == response.bsp_lapic_id {
            bsp = true;
            assert_eq!(crate::arch::timer::local_id(), info.lapic_id);
        } else {
            info.argument.store(next, Ordering::Relaxed);
            assert_eq!(info.entry.swap(entry as usize, Ordering::Release), 0);
            next += 1;
        }
    }
    assert!(bsp);
    assert_eq!(next, entries.len());
    next
}

/// # Safety
/// Called only by the Limine AP entry while the boot descriptor is retained.
pub unsafe fn processor_identity(info: *const CpuInfo) -> (usize, u32) {
    // SAFETY: the caller is running from a Limine-supplied descriptor.
    let info = unsafe { &*info };
    (info.argument.load(Ordering::Relaxed), info.lapic_id)
}

#[used]
#[unsafe(link_section = ".limine_requests_start")]
static START: [u64; 4] = [
    0xf6b8_f4b3_9de7_d1ae,
    0xfab9_1a69_40fc_b9cf,
    0x785c_6ed0_15d3_e316,
    0x181e_920a_7852_b9d9,
];

#[used]
#[unsafe(link_section = ".limine_requests")]
static BASE: Base = Base(UnsafeCell::new([
    0xf956_2b2d_5c95_a6c8,
    0x6a7b_3849_4453_6bdc,
    REVISION,
]));
#[used]
#[unsafe(link_section = ".limine_requests")]
static MEMORY: Request<Array<Entry>> =
    Request::new([0x67cf_3d9d_378a_806f, 0xe304_acdf_c50c_3c62], ());
#[used]
#[unsafe(link_section = ".limine_requests")]
static HHDM: Request<Value> = Request::new([0x48dc_f1cb_8ad2_b852, 0x6398_4e95_9a98_244b], ());
#[used]
#[unsafe(link_section = ".limine_requests")]
static PAGING: Request<Value, [u64; 3]> =
    Request::new([0x95c1_a0ed_ab09_44cb, 0xa4e5_cb38_42f7_488a], [0; 3]);
#[used]
#[unsafe(link_section = ".limine_requests")]
static SMP: Request<Processors, u64> =
    Request::new([0x95a6_7b81_9a1b_857e, 0xa0b6_1b72_3b6a_73e0], 1);
#[used]
#[unsafe(link_section = ".limine_requests")]
static STACK: Request<u64, u64> =
    Request::new([0x224e_f046_0a8e_8926, 0xe1cb_0fc2_5f46_ea3d], 128 * 1024);
#[used]
#[unsafe(link_section = ".limine_requests")]
static FRAMEBUFFER: Request<Array<()>> =
    Request::new([0x9d58_27dc_d881_dd75, 0xa314_8604_f6fa_b11b], ());
#[used]
#[unsafe(link_section = ".limine_requests")]
static MODULES: Request<Array<File>> =
    Request::new([0x3e7e_2797_02be_32af, 0xca1c_4f3b_d128_0cee], ());
#[used]
#[unsafe(link_section = ".limine_requests")]
static LOADER: Request<Loader> = Request::new([0xf550_38d8_e2a1_202f, 0x2794_26fc_f5f5_9740], ());

#[used]
#[unsafe(link_section = ".limine_requests_end")]
static END: [u64; 2] = [0xadc0_e053_1bb1_0d03, 0x9572_709f_3176_4c62];

pub struct BootInfo {
    entries: &'static [*const Entry],
    pub direct_map: u64,
    pub usable_bytes: u64,
    pub framebuffers: usize,
    pub modules: usize,
}

impl BootInfo {
    pub fn entries(&self) -> impl ExactSizeIterator<Item = &'static Entry> + '_ {
        self.entries.iter().map(|&entry| {
            assert!(
                !entry.is_null() && entry.is_aligned(),
                "invalid Limine map entry"
            );
            // SAFETY: the validated boot handoff owns the entry permanently.
            unsafe { &*entry }
        })
    }

    pub fn read() -> Self {
        // SAFETY: the marker is mapped, and the bootloader has completed its writes.
        let base = unsafe { BASE.0.get().read_volatile() };
        assert!(
            base[2] == 0 && base[1] == REVISION,
            "Limine base revision 6 required"
        );
        assert!(STACK.get().is_some(), "missing Limine stack response");
        assert_eq!(
            PAGING.get().expect("missing paging mode").value,
            0,
            "requires four-level paging"
        );
        let direct_map = HHDM.get().expect("missing HHDM").value;
        assert!(
            direct_map >= 0xffff_8000_0000_0000 && direct_map.is_multiple_of(4096),
            "invalid HHDM"
        );
        let mut info = Self {
            entries: MEMORY.get().expect("missing memory map").pointers(4096),
            direct_map,
            usable_bytes: 0,
            framebuffers: FRAMEBUFFER
                .get()
                .map_or(0, |response| response.pointers(64).len()),
            modules: MODULES
                .get()
                .map_or(0, |response| response.pointers(64).len()),
        };
        assert!(!info.entries.is_empty(), "empty memory map");

        let mut usable_bytes = 0u64;
        let mut last_usable_end = 0;
        for entry in info.entries() {
            let end = entry
                .base
                .checked_add(entry.length)
                .expect("memory range overflow");
            if entry.kind == USABLE {
                assert!(entry.base.is_multiple_of(4096) && end.is_multiple_of(4096));
                assert!(
                    entry.base >= last_usable_end,
                    "overlapping or unordered usable ranges"
                );
                direct_map.checked_add(end).expect("HHDM range overflow");
                last_usable_end = end;
                usable_bytes = usable_bytes
                    .checked_add(entry.length)
                    .expect("usable size overflow");
            }
        }
        assert!(usable_bytes != 0, "no usable RAM");
        info.usable_bytes = usable_bytes;
        if let Some(loader) = LOADER.get()
            && !loader.name.is_null()
            && !loader.version.is_null()
        {
            // SAFETY: trusted Limine response contains two retained NUL-terminated strings.
            let (name, version) =
                unsafe { (CStr::from_ptr(loader.name), CStr::from_ptr(loader.version)) };
            crate::log!(
                "BOOT loader={} {}",
                name.to_str().unwrap_or("?"),
                version.to_str().unwrap_or("?")
            );
        }
        info
    }
}
