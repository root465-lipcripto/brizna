use core::arch::{asm, x86_64::__cpuid};

use super::read_msr;
use crate::memory::Memory;

const APIC_BASE: u32 = 0x1b;
const TIMER_LVT: u32 = 0x320;
const DIVIDE: u32 = 0x3e0;
const INITIAL: u32 = 0x380;
const EOI: u32 = 0xb0;
pub const VECTOR: u8 = 0x20;

#[derive(Clone, Copy)]
pub enum Timer {
    Xapic(usize),
    X2apic,
}

impl Timer {
    pub fn init(memory: &mut Memory) -> Self {
        let cpu = __cpuid(1);
        assert_ne!(cpu.edx & (1 << 9), 0, "local APIC required");
        let base = read_msr(APIC_BASE);
        assert_ne!(base & (1 << 11), 0, "Limine must enable the local APIC");
        if base & (1 << 10) != 0 {
            Self::X2apic
        } else {
            let physical = base & 0x000f_ffff_ffff_f000;
            Self::Xapic(memory.map_device(physical).expect("local APIC mapping"))
        }
    }

    pub fn start(self) {
        // Limine masks the other local interrupt sources. Each CPU has an
        // independent timer even when the visible MMIO address is shared.
        self.write(DIVIDE, 0b0011);
        self.write(TIMER_LVT, (1 << 17) | u32::from(VECTOR));
        self.write(INITIAL, 625_000);
    }

    fn write(self, register: u32, value: u32) {
        match self {
            Self::Xapic(base) => {
                // SAFETY: base is a supervisor MMIO mapping of the enabled
                // local APIC, and register is an aligned architectural offset.
                unsafe { ((base + register as usize) as *mut u32).write_volatile(value) };
            }
            Self::X2apic => {
                // SAFETY: x2APIC is active. Callers supply writable APIC registers.
                unsafe {
                    asm!("wrmsr", in("ecx") 0x800 + register / 16, in("eax") value,
                        in("edx") 0u32, options(nostack, preserves_flags));
                }
            }
        }
    }

    pub fn acknowledge(self) {
        self.write(EOI, 0);
    }
}

pub fn local_id() -> u32 {
    if read_msr(APIC_BASE) & (1 << 10) != 0 {
        read_msr(0x802) as u32
    } else {
        __cpuid(1).ebx >> 24
    }
}
