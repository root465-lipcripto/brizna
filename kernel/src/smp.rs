use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use crate::{arch, boot, scheduler};

pub const MAX_CPUS: usize = 8;
static ONLINE: AtomicUsize = AtomicUsize::new(1);
static RUN: AtomicBool = AtomicBool::new(false);

pub fn start(expected: usize) {
    assert_eq!(boot::start_processors(secondary_entry), expected);
    for _ in 0..200_000_000 {
        if ONLINE.load(Ordering::Acquire) == expected {
            crate::log!("SMP ready cpus={expected}");
            return;
        }
        core::hint::spin_loop();
    }
    panic!(
        "SMP startup timed out: online={} expected={expected}",
        ONLINE.load(Ordering::Relaxed)
    );
}

pub fn release() {
    RUN.store(true, Ordering::Release);
}

extern "C" fn secondary_entry(info: *const boot::CpuInfo) -> ! {
    arch::disable_interrupts();
    // SAFETY: Limine releases this CPU with RDI referring to its retained descriptor.
    let (slot, lapic) = unsafe { boot::processor_identity(info) };
    scheduler::init_secondary(slot, lapic);
    ONLINE.fetch_add(1, Ordering::AcqRel);
    while !RUN.load(Ordering::Acquire) {
        core::hint::spin_loop();
    }
    scheduler::enter();
    panic!("AP returned from the scheduler");
}
