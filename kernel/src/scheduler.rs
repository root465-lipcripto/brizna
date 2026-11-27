use core::{arch::asm, ptr::addr_of_mut};

#[cfg(feature = "guest-test")]
use crate::memory::Access;
use crate::{
    arch::{
        self, Context,
        timer::{self, Timer},
    },
    boot,
    memory::{AddressSpace, Memory},
};
#[cfg(feature = "guest-test")]
use brizna_abi::fixture;
use brizna_abi::{self as abi, call, error};

pub const START_VECTOR: u8 = 0x81;
const SLOTS: usize = 8;
const STACK_SIZE: usize = 32 * 1024;

#[repr(align(16))]
struct Stack([u8; STACK_SIZE]);
static mut KERNEL_STACKS: [Stack; SLOTS] = [const { Stack([0; STACK_SIZE]) }; SLOTS];
static mut SCHEDULER: Option<Scheduler> = None;

#[derive(Clone, Copy)]
enum Role {
    Init,
    #[cfg(feature = "guest-test")]
    Worker(usize),
    #[cfg(feature = "guest-test")]
    Probe(u8),
}

struct Process {
    name: &'static str,
    pid: u64,
    role: Role,
    regs: Context,
    space: AddressSpace,
    ticks: u64,
}

struct Scheduler {
    memory: Memory,
    timer: Timer,
    idle: Context,
    current: Option<usize>,
    processes: [Option<Process>; SLOTS],
    ticks: u64,
    next_pid: u64,
    baseline: (usize, usize),
    init_exit: Option<u64>,
    #[cfg(feature = "guest-test")]
    test: Test,
}

#[cfg(feature = "guest-test")]
#[derive(Default)]
struct Test {
    last_work: [u64; 2],
    progress: [u64; 2],
    faults: u8,
    faults_complete_at: u64,
}

pub fn run(mut memory: Memory) {
    let timer = Timer::init(&mut memory);
    let baseline = memory.stats();
    let mut scheduler = Scheduler {
        memory,
        timer,
        idle: Context::empty(),
        current: None,
        processes: [const { None }; SLOTS],
        ticks: 0,
        next_pid: 1,
        baseline,
        init_exit: None,
        #[cfg(feature = "guest-test")]
        test: Test::default(),
    };
    scheduler.spawn("init", Role::Init, u64::from(cfg!(feature = "guest-test")));
    #[cfg(feature = "guest-test")]
    {
        let first = scheduler.spawn("worker", Role::Worker(0), 0);
        let process = scheduler.processes[first].as_ref().unwrap();
        scheduler
            .memory
            .map(&process.space, fixture::PRIVATE_PAGE, Access::Write)
            .unwrap();
        scheduler.spawn("worker", Role::Worker(1), 0);
        for index in 1..=3 {
            scheduler.spawn("probe", Role::Probe(index), u64::from(index));
        }
    }

    arch::disable_float();
    // SAFETY: startup runs once with IF clear. No Rust reference to the state
    // is held when assembly invokes the scheduler gate.
    unsafe {
        addr_of_mut!(SCHEDULER).write(Some(scheduler));
        asm!("int 0x81", clobber_abi("C"));
    }
    // SAFETY: execution here resumed the bootstrap context with IF clear.
    let scheduler = unsafe { &*addr_of_mut!(SCHEDULER) }.as_ref().unwrap();
    assert_eq!(
        scheduler.init_exit,
        Some(0),
        "init did not complete successfully"
    );
    assert_eq!(
        scheduler.memory.stats(),
        scheduler.baseline,
        "process frames leaked"
    );
    #[cfg(feature = "guest-test")]
    {
        let test = &scheduler.test;
        assert!(test.progress.iter().all(|&count| count >= 2));
        crate::log!(
            "SCHED user ticks={} samples={:?} progress={:?}",
            scheduler.ticks,
            test.progress,
            test.last_work
        );
        crate::test_pass("scheduler.preemption");
        crate::test_pass("user.syscall");
        assert_eq!(test.faults, 0b111);
        assert!(scheduler.ticks > test.faults_complete_at);
        crate::test_pass("user.isolation");
        crate::test_pass("user.cleanup");
    }
}

impl Scheduler {
    fn spawn(&mut self, name: &'static str, role: Role, argument: u64) -> usize {
        let slot = self
            .processes
            .iter()
            .position(Option::is_none)
            .expect("process table full");
        let (space, rip) = self
            .memory
            .load_image(boot::program(name))
            .expect("cannot load user ELF");
        let pid = self.next_pid;
        self.next_pid = pid.checked_add(1).expect("PID exhausted");
        let regs = Context::user(rip, abi::STACK_TOP - 8, argument);
        crate::log!("PROC start pid={} program={} entry={:#x}", pid, name, rip);
        self.processes[slot] = Some(Process {
            name,
            pid,
            role,
            regs,
            space,
            ticks: 0,
        });
        slot
    }

    fn select(&mut self, after: Option<usize>) -> *mut Context {
        let first = after.map_or(0, |slot| (slot + 1) % SLOTS);
        self.current = (0..SLOTS)
            .map(|offset| (first + offset) % SLOTS)
            .find(|&slot| self.processes[slot].is_some());
        if let Some(slot) = self.current {
            let process = self.processes[slot].as_mut().unwrap();
            // SAFETY: the index selects a disjoint permanently mapped kernel stack.
            let top = unsafe {
                addr_of_mut!((*addr_of_mut!(KERNEL_STACKS))[slot].0)
                    .cast::<u8>()
                    .add(STACK_SIZE)
            };
            arch::kernel_stack(top as u64);
            self.memory.activate(Some(&process.space));
            &mut process.regs
        } else {
            self.memory.activate(None);
            &mut self.idle
        }
    }

    fn cleanup(&mut self, slot: usize) -> Process {
        self.memory.activate(None);
        self.processes[slot].take().expect("current process exists")
    }

    fn timer(&mut self, frame: &mut Context) -> *mut Context {
        self.timer.acknowledge();
        self.ticks += 1;
        let Some(slot) = self.current else {
            return frame;
        };
        assert!(frame.is_user(), "timer interrupted the kernel");
        let process = self.processes[slot].as_mut().unwrap();
        process.ticks += 1;
        process.regs = *frame;
        #[cfg(feature = "guest-test")]
        if let Role::Worker(index) = process.role {
            if frame.r12 > self.test.last_work[index] {
                self.test.last_work[index] = frame.r12;
                self.test.progress[index] += 1;
            }
            if self.test.faults == 0b111
                && self.ticks >= self.test.faults_complete_at + 4
                && self.init_exit == Some(0)
                && self.test.progress.iter().all(|&count| count >= 2)
            {
                self.memory.activate(None);
                for entry in &mut self.processes {
                    if let Some(process) = entry.take() {
                        self.memory.destroy_space(process.space);
                    }
                }
            }
        }
        self.select(Some(slot))
    }

    fn syscall(&mut self, frame: &mut Context, slot: usize) -> *mut Context {
        let process = self.processes[slot].as_mut().unwrap();
        frame.rax = match frame.rax {
            call::ABI_VERSION => {
                crate::log!(
                    "PROC syscall pid={} cs={:#x} cpl={}",
                    process.pid,
                    frame.cs,
                    frame.cs & 3
                );
                abi::VERSION
            }
            call::CLOCK => self.ticks,
            call::WRITE => debug_write(&self.memory, process, frame.rdi, frame.rsi) as u64,
            call::YIELD => {
                frame.rax = 0;
                process.regs = *frame;
                return self.select(Some(slot));
            }
            call::EXIT => {
                let process = self.cleanup(slot);
                if matches!(process.role, Role::Init) {
                    self.init_exit = Some(frame.rdi);
                }
                #[cfg(feature = "guest-test")]
                assert!(
                    matches!(process.role, Role::Init) && frame.rdi == 0,
                    "unexpected test process exit"
                );
                crate::log!(
                    "PROC exit pid={} status={} ticks={}",
                    process.pid,
                    frame.rdi,
                    process.ticks
                );
                self.memory.destroy_space(process.space);
                return self.select(Some(slot));
            }
            _ => error::NO_SYSCALL as u64,
        };
        frame
    }

    fn fault(&mut self, frame: &Context, slot: usize) -> *mut Context {
        let address = if frame.vector == 14 {
            arch::fault_address()
        } else {
            0
        };
        let process = self.cleanup(slot);
        crate::log!(
            "FAULT user pid={} program={} vector={} error={:#x} address={:#x}",
            process.pid,
            process.name,
            frame.vector,
            frame.error,
            address
        );
        #[cfg(feature = "guest-test")]
        {
            let Role::Probe(probe) = process.role else {
                panic!("unexpected guest user fault")
            };
            let (expected_address, expected_error) = match probe {
                1 => (fixture::KERNEL_TEXT, 5),
                2 => (fixture::PRIVATE_PAGE, 4),
                3 => (abi::STACK_TOP - (abi::STACK_PAGES + 1) * abi::PAGE_SIZE, 4),
                _ => unreachable!(),
            };
            assert_eq!(
                (frame.vector, frame.error, address),
                (14, expected_error, expected_address)
            );
            self.test.faults |= 1 << (probe - 1);
            if self.test.faults == 0b111 {
                self.test.faults_complete_at = self.ticks;
            }
        }
        self.memory.destroy_space(process.space);
        self.select(Some(slot))
    }
}

pub fn interrupt(frame: &mut Context) -> *mut Context {
    // SAFETY: all scheduler gates clear IF. On the sole CPU state is
    // exclusively borrowed until the dispatcher returns the selected frame.
    let scheduler = unsafe { &mut *addr_of_mut!(SCHEDULER) }
        .as_mut()
        .expect("scheduler initialized");
    if frame.vector == u64::from(START_VECTOR) {
        assert!(scheduler.current.is_none() && !frame.is_user());
        scheduler.idle = *frame;
        return scheduler.select(None);
    }
    if frame.vector == u64::from(timer::VECTOR) {
        return scheduler.timer(frame);
    }

    assert!(frame.is_user());
    let slot = scheduler.current.expect("user trap without a process");
    if frame.vector == u64::from(abi::VECTOR) {
        scheduler.syscall(frame, slot)
    } else {
        scheduler.fault(frame, slot)
    }
}

fn debug_write(memory: &Memory, process: &Process, pointer: u64, length: u64) -> i64 {
    if length > abi::TEXT_LIMIT as u64 {
        return error::INVALID;
    }
    if length == 0 {
        return 0;
    }
    let mut buffer = [0u8; abi::TEXT_LIMIT];
    let buffer = &mut buffer[..length as usize];
    if memory
        .copy_from_user(&process.space, pointer, buffer)
        .is_err()
    {
        return error::FAULT;
    }
    // Keep user output on one line and outside the test runner's record grammar.
    for byte in buffer.iter_mut() {
        if !(0x20..=0x7e).contains(byte) {
            *byte = b'?';
        }
    }
    crate::log!(
        "USER {} {}",
        process.pid,
        core::str::from_utf8(buffer).unwrap()
    );
    length as i64
}
