#![no_std]
#![no_main]

mod arch;
mod ata;
mod boot;
mod capability;
mod ipc;
mod memory;
mod scheduler;
mod serial;
mod smp;
mod spin;
mod trace;

use core::panic::PanicInfo;

#[unsafe(no_mangle)]
extern "C" fn _start() -> ! {
    arch::disable_interrupts();
    serial::init();
    log!("BOOT brizna {}", env!("CARGO_PKG_VERSION"));
    test_pass("boot.entry");
    let boot = boot::BootInfo::read();
    log!(
        "BOOT memory entries={} usable_bytes={} hhdm={:#x} framebuffers={} modules={}",
        boot.entries().len(),
        boot.usable_bytes,
        boot.direct_map,
        boot.framebuffers,
        boot.modules
    );
    test_pass("boot.protocol");

    arch::init();
    test_pass("boot.tables");
    #[cfg(feature = "guest-test")]
    {
        arch::probe_exception();
        test_pass("boot.breakpoint");
    }
    let memory = memory::Memory::init(&boot);
    scheduler::run(memory);
    log!("BOOT ready");
    test_pass("boot.ready");
    #[cfg(feature = "guest-test")]
    {
        log!("BRIZNA DONE");
        arch::out8(0xf4, 0x10);
    }
    arch::idle()
}

fn test_pass(_id: &str) {
    #[cfg(feature = "guest-test")]
    log!("BRIZNA PASS {}", _id);
}

#[panic_handler]
fn panic(info: &PanicInfo<'_>) -> ! {
    arch::disable_interrupts();
    log!("PANIC {}", info);
    #[cfg(feature = "guest-test")]
    arch::out8(0xf4, 0x11);
    arch::halt()
}
