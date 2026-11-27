pub mod timer;

use core::{
    arch::{asm, global_asm},
    mem::size_of,
    ptr::addr_of_mut,
};

global_asm!(include_str!("entry.S"));

const KERNEL_CODE: u16 = 8;
const KERNEL_DATA: u16 = 16;
const TSS_SELECTOR: u16 = 40;
const CPU_INDEX_MSR: u32 = 0xc000_0102;
use crate::smp::MAX_CPUS;

#[repr(C, packed)]
struct TaskState {
    reserved: u32,
    rsp: [u64; 3],
    reserved2: u64,
    ist: [u64; 7],
    reserved3: u64,
    reserved4: u16,
    io_map: u16,
}

const EMPTY_TSS: TaskState = TaskState {
    reserved: 0,
    rsp: [0; 3],
    reserved2: 0,
    ist: [0; 7],
    reserved3: 0,
    reserved4: 0,
    io_map: size_of::<TaskState>() as u16,
};
static mut TSS: [TaskState; MAX_CPUS] = [EMPTY_TSS; MAX_CPUS];
const BASE_GDT: [u64; 7] = [
    0,
    0x00af_9a00_0000_ffff,
    0x00cf_9200_0000_ffff,
    0x00cf_f200_0000_ffff,
    0x00af_fa00_0000_ffff,
    0,
    0,
];

static mut GDT: [[u64; 7]; MAX_CPUS] = [BASE_GDT; MAX_CPUS];

#[repr(C, align(16))]
struct Stack([u8; 16 * 1024]);
static mut EMERGENCY_STACK: Stack = Stack([0; 16 * 1024]);

#[repr(C, packed)]
struct TablePointer {
    limit: u16,
    base: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Gate {
    offset_low: u16,
    selector: u16,
    ist: u8,
    attributes: u8,
    offset_mid: u16,
    offset_high: u32,
    zero: u32,
}

impl Gate {
    const fn missing() -> Self {
        Self {
            offset_low: 0,
            selector: 0,
            ist: 0,
            attributes: 0,
            offset_mid: 0,
            offset_high: 0,
            zero: 0,
        }
    }

    fn interrupt(address: usize, ist: u8, dpl: u8) -> Self {
        Self {
            offset_low: address as u16,
            selector: KERNEL_CODE,
            ist,
            attributes: 0x8e | (dpl << 5),
            offset_mid: (address >> 16) as u16,
            offset_high: (address >> 32) as u32,
            zero: 0,
        }
    }
}

static mut IDT: [Gate; 256] = [Gate::missing(); 256];

unsafe extern "C" {
    static brizna_vectors: [usize; 32];
    fn brizna_unexpected();
    fn brizna_vector_32();
    fn brizna_vector_128();
    fn brizna_vector_129();
    fn brizna_vector_255();
    fn brizna_load_gdt(gdt: *const TablePointer, code: u64, data: u64, tss: u16);
}

pub fn init() {
    let idt = addr_of_mut!(IDT);
    // SAFETY: the BSP builds the shared IDT once, before releasing APs.
    unsafe {
        let entries = idt.cast::<Gate>();
        for vector in 0..256 {
            entries.add(vector).write(Gate::interrupt(
                brizna_unexpected as *const () as usize,
                0,
                0,
            ));
        }
        for (vector, &address) in brizna_vectors.iter().enumerate() {
            entries
                .add(vector)
                .write(Gate::interrupt(address, u8::from(vector == 8), 0));
        }
        entries.add(timer::VECTOR as usize).write(Gate::interrupt(
            brizna_vector_32 as *const () as usize,
            0,
            0,
        ));
        entries
            .add(crate::scheduler::START_VECTOR as usize)
            .write(Gate::interrupt(
                brizna_vector_129 as *const () as usize,
                0,
                0,
            ));
        entries
            .add(brizna_abi::VECTOR as usize)
            .write(Gate::interrupt(
                brizna_vector_128 as *const () as usize,
                0,
                3,
            ));
        entries.add(255).write(Gate::interrupt(
            brizna_vector_255 as *const () as usize,
            0,
            0,
        ));
    }
    let emergency = addr_of_mut!(EMERGENCY_STACK) as u64 + size_of::<Stack>() as u64;
    init_cpu(0, emergency);
}

pub fn init_cpu(slot: usize, emergency: u64) {
    assert!(slot < MAX_CPUS);
    // SAFETY: slot is unique to this CPU. BSP published the permanent IDT
    // and stack mappings before releasing APs. LTR sets this CPU's busy bit.
    unsafe {
        let tss = addr_of_mut!(TSS).cast::<TaskState>().add(slot);
        let gdt = addr_of_mut!(GDT).cast::<[u64; 7]>().add(slot);
        addr_of_mut!((*tss).ist)
            .cast::<u64>()
            .write_unaligned(emergency);
        let base = tss as u64;
        let limit = size_of::<TaskState>() as u64 - 1;
        let entries = gdt.cast::<u64>();
        entries.add(5).write(
            limit | ((base & 0xff_ffff) << 16) | (0x89 << 40) | ((base & 0xff00_0000) << 32),
        );
        entries.add(6).write(base >> 32);
        brizna_load_gdt(
            &TablePointer {
                limit: (size_of::<[u64; 7]>() - 1) as u16,
                base: gdt as u64,
            },
            u64::from(KERNEL_CODE),
            u64::from(KERNEL_DATA),
            TSS_SELECTOR,
        );
        let pointer = TablePointer {
            limit: (size_of::<[Gate; 256]>() - 1) as u16,
            base: addr_of_mut!(IDT) as u64,
        };
        asm!("lidt [{}]", in(reg) &pointer, options(readonly, nostack, preserves_flags));
        asm!("wrmsr", in("ecx") CPU_INDEX_MSR, in("eax") slot as u32,
            in("edx") 0u32, options(nostack, preserves_flags));
    }

    let (cs, tr, cr0, cr4): (u16, u16, u64, u64);
    // SAFETY: reads selectors and control registers in Ring 0.
    unsafe {
        asm!("mov {cs:x}, cs", "str {tr:x}", "mov {cr0}, cr0", "mov {cr4}, cr4",
            cs = out(reg) cs, tr = out(reg) tr, cr0 = out(reg) cr0, cr4 = out(reg) cr4,
            options(nomem, nostack, preserves_flags));
    }
    assert_eq!(cs, KERNEL_CODE);
    assert_eq!(tr, TSS_SELECTOR);
    assert_eq!(cr4 & (1 << 12), 0, "LA57 is enabled");
    assert_ne!(cr0 & (1 << 31), 0, "paging is disabled");
    assert_ne!(
        read_msr(0xc000_0080) & (1 << 10),
        0,
        "CPU is outside long mode"
    );
    if slot == 0 {
        crate::log!(
            "BOOT x86_64 long mode cs={:#x} tr={:#x} GDT/IDT/TSS active",
            cs,
            tr
        );
    }
}

// Mirrors entry.S, including the five words pushed by IA-32e interrupt entry.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Context {
    pub r15: u64,
    pub r14: u64,
    pub r13: u64,
    pub r12: u64,
    pub r11: u64,
    pub r10: u64,
    pub r9: u64,
    pub r8: u64,
    pub rdi: u64,
    pub rsi: u64,
    pub rbp: u64,
    pub rdx: u64,
    pub rcx: u64,
    pub rbx: u64,
    pub rax: u64,
    pub vector: u64,
    pub error: u64,
    pub rip: u64,
    pub cs: u64,
    pub rflags: u64,
    pub rsp: u64,
    pub ss: u64,
}

impl Context {
    pub const fn empty() -> Self {
        Self {
            r15: 0,
            r14: 0,
            r13: 0,
            r12: 0,
            r11: 0,
            r10: 0,
            r9: 0,
            r8: 0,
            rdi: 0,
            rsi: 0,
            rbp: 0,
            rdx: 0,
            rcx: 0,
            rbx: 0,
            rax: 0,
            vector: 0,
            error: 0,
            rip: 0,
            cs: 0,
            rflags: 0,
            rsp: 0,
            ss: 0,
        }
    }

    pub fn kernel(rip: u64, rsp: u64) -> Self {
        Self {
            rip,
            rsp,
            cs: u64::from(KERNEL_CODE),
            ss: u64::from(KERNEL_DATA),
            rflags: 0x202,
            ..Self::empty()
        }
    }

    pub fn user(rip: u64, rsp: u64, argument: u64) -> Self {
        Self {
            rip,
            rsp,
            rdi: argument,
            cs: 0x23,
            ss: 0x1b,
            rflags: 0x202,
            ..Self::empty()
        }
    }

    pub fn is_user(&self) -> bool {
        self.cs & 3 == 3
    }
}

#[unsafe(no_mangle)]
extern "C" fn brizna_interrupt(frame: &mut Context) -> *mut Context {
    if frame.vector == 3 && frame.cs == u64::from(KERNEL_CODE) {
        #[cfg(feature = "guest-test")]
        BREAKPOINTS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        return frame;
    }
    if frame.vector == u64::from(timer::VECTOR)
        || frame.vector == u64::from(crate::scheduler::START_VECTOR)
        || (frame.is_user() && frame.vector != 255 && !matches!(frame.vector, 2 | 8 | 18))
    {
        return crate::scheduler::interrupt(frame);
    }
    if frame.vector == 255 {
        return frame;
    }
    panic!(
        "kernel exception vector={} error={:#x} rip={:#x}",
        frame.vector, frame.error, frame.rip
    );
}

#[cfg(feature = "guest-test")]
static BREAKPOINTS: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

#[cfg(feature = "guest-test")]
pub fn probe_exception() {
    use core::sync::atomic::Ordering::Relaxed;
    let before = BREAKPOINTS.load(Relaxed);
    // SAFETY: IDT, GDT and the boot stack are already installed. INT3 returns to the next instruction.
    unsafe { asm!("int3") };
    assert_eq!(BREAKPOINTS.load(Relaxed), before + 1);
}

fn read_msr(register: u32) -> u64 {
    let (lo, hi): (u32, u32);
    // SAFETY: only used for architectural EFER in long mode on this CPU.
    unsafe {
        asm!("rdmsr", in("ecx") register, out("eax") lo, out("edx") hi, options(nomem, nostack, preserves_flags))
    };
    (u64::from(hi) << 32) | u64::from(lo)
}

pub fn disable_interrupts() {
    // SAFETY: executes in Ring 0; callers control initialization and failure paths.
    unsafe { asm!("cli", options(nostack)) };
}

pub fn halt() -> ! {
    disable_interrupts();
    loop {
        // SAFETY: Ring 0, with maskable interrupts off. Loop tolerates NMI wakeups.
        unsafe { asm!("hlt", options(nomem, nostack)) };
    }
}

pub fn in8(port: u16) -> u8 {
    let byte;
    // SAFETY: trusted kernel device code supplies ports, at IOPL 0.
    unsafe {
        asm!("in al, dx", in("dx") port, out("al") byte, options(nomem, nostack, preserves_flags))
    };
    byte
}

pub fn out8(port: u16, byte: u8) {
    // SAFETY: trusted kernel device code supplies ports, at IOPL 0.
    unsafe {
        asm!("out dx, al", in("dx") port, in("al") byte, options(nomem, nostack, preserves_flags))
    };
}

pub fn enable_page_protection() {
    let efer = read_msr(0xc000_0080);
    let mut cr0: u64;
    let cr4: u64;
    // SAFETY: these controls are valid in long mode on the boot CPU.
    unsafe {
        asm!("mov {}, cr4", out(reg) cr4, options(nomem, nostack, preserves_flags));
        asm!("mov {}, cr0", out(reg) cr0, options(nomem, nostack, preserves_flags));
    }
    assert_eq!(cr4 & (1 << 17), 0, "PCID is unsupported");
    assert_ne!(efer & (1 << 11), 0, "NX is required");
    cr0 |= 1 << 16;
    // SAFETY: supervisor writes must honor read-only page mappings. Preserve other CR0 bits.
    unsafe { asm!("mov cr0, {}", in(reg) cr0, options(nostack, preserves_flags)) };
}

pub fn cpu_index() -> usize {
    read_msr(CPU_INDEX_MSR) as usize
}

pub fn kernel_stacks(slot: usize, entry: u64, emergency: u64) {
    assert!(slot < MAX_CPUS && entry.is_multiple_of(16) && emergency.is_multiple_of(16));
    // SAFETY: only the current CPU touches its TSS fields with IF clear.
    unsafe {
        let tss = addr_of_mut!(TSS).cast::<TaskState>().add(slot);
        addr_of_mut!((*tss).rsp)
            .cast::<u64>()
            .write_unaligned(entry);
        addr_of_mut!((*tss).ist)
            .cast::<u64>()
            .write_unaligned(emergency);
    }
}

pub fn fault_address() -> u64 {
    let address: u64;
    // SAFETY: architectural CR2 read in Ring 0.
    unsafe { asm!("mov {}, cr2", out(reg) address, options(nomem, nostack, preserves_flags)) };
    address
}

pub fn disable_float() {
    let mut cr0: u64;
    // SAFETY: setting TS prevents x87/SIMD use without saving unscheduled FP state.
    unsafe {
        asm!("mov {}, cr0", out(reg) cr0, options(nomem, nostack, preserves_flags));
        asm!("mov cr0, {}", in(reg) cr0 | (1 << 3), options(nostack, preserves_flags));
    }
}

pub fn idle() -> ! {
    loop {
        // SAFETY: the IDT and timer are installed. STI's interrupt shadow
        // defers the next maskable interrupt until HLT executes.
        unsafe { asm!("sti", "hlt", "cli", options(nostack)) };
    }
}
