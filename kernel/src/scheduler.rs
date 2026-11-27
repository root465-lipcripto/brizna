use core::{
    arch::asm,
    ptr::addr_of_mut,
    sync::atomic::{AtomicU64, Ordering::Relaxed},
};

use crate::{
    arch::{Context, timer::Timer},
    memory::Memory,
};

pub const START_VECTOR: u8 = 0x81;
const TASKS: usize = 2;

#[repr(align(16))]
struct Stack([u8; 32 * 1024]);
static mut STACKS: [Stack; TASKS] = [const { Stack([0; 32 * 1024]) }; TASKS];
static WORK: [AtomicU64; TASKS] = [const { AtomicU64::new(0) }; TASKS];

struct Scheduler {
    timer: Timer,
    idle: Context,
    active: bool,
    current: Option<usize>,
    ready: [Context; TASKS],
    ticks: u64,
    preemptions: [u64; TASKS],
}

static mut SCHEDULER: Option<Scheduler> = None;

pub fn run(memory: &mut Memory) {
    let timer = Timer::init(memory);
    let entries: [extern "C" fn() -> !; TASKS] = [worker::<0>, worker::<1>];
    let ready = core::array::from_fn(|index| {
        // SAFETY: each task gets a disjoint aligned static kernel stack,
        // and the scheduler initializes its context before making it runnable.
        let top = unsafe {
            let stack = addr_of_mut!((*addr_of_mut!(STACKS))[index].0);
            stack.cast::<u8>().add(core::mem::size_of::<Stack>()) as u64
        };
        Context::kernel(entries[index] as usize as u64, top - 8)
    });

    // SAFETY: interrupts are off and this is the one-time initialization.
    unsafe {
        addr_of_mut!(SCHEDULER).write(Some(Scheduler {
            timer,
            idle: Context::empty(),
            active: false,
            current: None,
            ready,
            ticks: 0,
            preemptions: [0; TASKS],
        }));
        asm!("int 0x81", clobber_abi("C"));
    }
    // The start gate returns to the saved bootstrap frame only when both
    // CPU-bound workers have been preempted and observed to make progress.
    assert!(WORK.iter().all(|count| count.load(Relaxed) != 0));
}

pub fn interrupt(frame: &mut Context) -> *mut Context {
    // SAFETY: only these interrupt gates access the scheduler after init.
    // Gates clear IF and there is one CPU. No Rust borrow survives dispatch.
    let scheduler = unsafe { &mut *addr_of_mut!(SCHEDULER) }
        .as_mut()
        .expect("scheduler initialized");
    if frame.vector == u64::from(START_VECTOR) {
        assert!(!scheduler.active && scheduler.current.is_none());
        scheduler.active = true;
        scheduler.idle = *frame;
        scheduler.current = Some(0);
        return &mut scheduler.ready[0];
    }

    scheduler.timer.acknowledge();
    scheduler.ticks += 1;
    let Some(current) = scheduler.current else {
        return frame;
    };
    scheduler.preemptions[current] += 1;
    if scheduler.ticks >= 8
        && scheduler.preemptions.iter().all(|&count| count >= 2)
        && WORK.iter().all(|count| count.load(Relaxed) != 0)
    {
        scheduler.current = None;
        scheduler.active = false;
        crate::log!(
            "SCHED timer ticks={} preemptions={}/{} work={}/{}",
            scheduler.ticks,
            scheduler.preemptions[0],
            scheduler.preemptions[1],
            WORK[0].load(Relaxed),
            WORK[1].load(Relaxed)
        );
        crate::test_pass("scheduler.preemption");
        return &mut scheduler.idle;
    }
    scheduler.ready[current] = *frame;
    let next = (current + 1) % TASKS;
    scheduler.current = Some(next);
    &mut scheduler.ready[next]
}

extern "C" fn worker<const INDEX: usize>() -> ! {
    loop {
        WORK[INDEX].fetch_add(1, Relaxed);
        core::hint::spin_loop();
    }
}
