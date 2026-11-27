use core::arch::asm;

#[cfg(feature = "guest-test")]
use crate::memory::Access;
use crate::{
    arch::{
        self, Context,
        timer::{self, Timer},
    },
    boot,
    capability::{Capability, Device, Object, Program, Table},
    ipc::Ipc,
    memory::{AddressSpace, Memory},
    smp::{self, MAX_CPUS},
    spin::SpinLock,
    trace::{Event, Trace},
};
#[cfg(feature = "guest-test")]
use brizna_abi::fixture;
use brizna_abi::{self as abi, Message, call, error, lifecycle, rights};

pub const START_VECTOR: u8 = 0x81;
const SLOTS: usize = 16;
#[cfg(feature = "guest-test")]
const ALL_FAULTS: u8 = 0b1_1111;

static SCHEDULER: SpinLock<Option<Scheduler>> = SpinLock::new(None);

#[derive(Clone, Copy)]
enum Role {
    Init,
    Program,
    #[cfg(feature = "guest-test")]
    Worker(usize),
    #[cfg(feature = "guest-test")]
    Probe(u8),
}

#[derive(Clone, Copy)]
struct Pending {
    endpoint: usize,
    pointer: u64,
    deadline: Option<u64>,
}

#[derive(Clone, Copy)]
struct CpuStacks {
    entry: u64,
    idle: u64,
    emergency: u64,
}

struct Cpu {
    stacks: CpuStacks,
    ticks: u64,
    current: Option<usize>,
}

struct Process {
    name: &'static str,
    pid: u64,
    role: Role,
    regs: Context,
    space: AddressSpace,
    ticks: u64,
    affinity: Option<usize>,
    caps: Table,
    waiting: Option<Pending>,
    monitor: Option<usize>,
}

struct Scheduler {
    memory: Memory,
    timer: Timer,
    cpus: [Cpu; MAX_CPUS],
    cpu_count: usize,
    boot_handles: [u64; abi::bootstrap::COUNT],
    disk: Option<crate::ata::Disk>,
    console_ready: bool,
    bootstrap: Option<Context>,
    ipc: Ipc,
    trace: Trace,
    next_handle: u64,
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
    last_work: [u64; MAX_CPUS],
    progress: [u64; MAX_CPUS],
    after_fault: [u64; MAX_CPUS],
    cpu_mask: usize,
    overlaps: u64,
    draining: bool,
    faults: u8,
    faults_complete_at: u64,
    service_faults: u64,
}

pub fn run(mut memory: Memory) {
    let timer = Timer::init(&mut memory);
    let cpu_count = boot::cpu_count();
    let cpus = core::array::from_fn(|slot| {
        let stacks = if slot < cpu_count {
            CpuStacks {
                entry: memory.init_stack(3 * slot),
                idle: memory.init_stack(3 * slot + 1),
                emergency: memory.init_stack(3 * slot + 2),
            }
        } else {
            CpuStacks {
                entry: 0,
                idle: 0,
                emergency: 0,
            }
        };
        Cpu {
            stacks,
            ticks: 0,
            current: None,
        }
    });
    arch::kernel_stacks(0, cpus[0].stacks.entry, cpus[0].stacks.emergency);
    crate::log!("MEMORY guarded supervisor stacks={}", cpu_count * 3);
    crate::test_pass("memory.kernel_guards");
    let baseline = memory.stats();
    let mut scheduler = Scheduler {
        memory,
        timer,
        cpus,
        cpu_count,
        boot_handles: [0; abi::bootstrap::COUNT],
        disk: (!cfg!(feature = "guest-test"))
            .then(crate::ata::Disk::probe)
            .flatten(),
        console_ready: false,
        bootstrap: None,
        ipc: Ipc::new(),
        trace: Trace::new(),
        next_handle: 1,
        processes: [const { None }; SLOTS],
        ticks: 0,
        next_pid: 1,
        baseline,
        init_exit: None,
        #[cfg(feature = "guest-test")]
        test: Test::default(),
    };
    scheduler.trace.push(0, Event::Boot, 0, 0);
    let init = scheduler
        .spawn("init", Role::Init, u64::from(cfg!(feature = "guest-test")))
        .expect("init ELF");
    let grants = [
        (Program::Peer, rights::SPAWN),
        (Program::Ramfs, rights::SPAWN),
        (Program::Supervisor, rights::SPAWN),
        (Program::Service, rights::SPAWN | rights::DELEGATE),
        (Program::Heartbeat, rights::SPAWN | rights::DELEGATE),
    ]
    .map(|(program, rights)| {
        scheduler
            .grant(
                init,
                Capability {
                    object: Object::Program(program),
                    rights,
                },
            )
            .expect("initial program capability")
    });
    let context = &mut scheduler.processes[init].as_mut().unwrap().regs;
    [
        context.rsi,
        context.rdx,
        context.rcx,
        context.r8,
        context.r9,
    ] = grants;
    if !cfg!(feature = "guest-test") {
        let capabilities = [
            Capability {
                object: Object::Program(Program::Registry),
                rights: rights::SPAWN,
            },
            Capability {
                object: Object::Program(Program::Shell),
                rights: rights::SPAWN,
            },
            Capability {
                object: Object::Program(Program::Counter),
                rights: rights::SPAWN | rights::DELEGATE,
            },
            Capability {
                object: Object::Device(Device::Console),
                rights: rights::READ | rights::WRITE | rights::DELEGATE,
            },
            Capability {
                object: Object::Device(Device::Disk),
                rights: rights::READ | rights::WRITE | rights::DELEGATE,
            },
            Capability {
                object: Object::Program(Program::RegistryCheck),
                rights: rights::SPAWN,
            },
        ];
        scheduler.boot_handles = capabilities.map(|cap| scheduler.grant(init, cap).unwrap());
        crate::log!(
            "DEVICE ata={}",
            if scheduler.disk.is_some() {
                "ready"
            } else {
                "absent"
            }
        );
    }
    #[cfg(feature = "guest-test")]
    {
        for cpu in 0..cpu_count.max(2) {
            let worker = scheduler.spawn("worker", Role::Worker(cpu), 0).unwrap();
            let process = scheduler.processes[worker].as_mut().unwrap();
            if cpu_count > 1 {
                process.affinity = Some(cpu);
            }
            if cpu == 0 {
                scheduler
                    .memory
                    .map(&process.space, fixture::PRIVATE_PAGE, Access::Write)
                    .unwrap();
            }
        }
        for index in 1..=5 {
            scheduler
                .spawn("probe", Role::Probe(index), u64::from(index))
                .unwrap();
        }
    }

    arch::disable_float();
    *SCHEDULER.lock() = Some(scheduler);
    smp::start(cpu_count);
    timer.start();
    crate::log!("SMP cpu=0 lapic={} online", timer::local_id());
    smp::release();
    enter();

    // The BSP has returned to bootstrap with IF clear. Any AP interrupt
    // enters through the same lock even during final guest verification.
    let state = SCHEDULER.lock();
    let scheduler = state.as_ref().expect("scheduler initialized");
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
    scheduler.trace.export();
    assert!(scheduler.ipc.empty(), "endpoint leak after process cleanup");
    #[cfg(feature = "guest-test")]
    {
        let test = &scheduler.test;
        let workers = scheduler.cpu_count.max(2);
        assert!(test.progress[..workers].iter().all(|&count| count >= 2));
        crate::log!(
            "SCHED user ticks={} samples={:?} progress={:?}",
            scheduler.ticks,
            &test.progress[..workers],
            &test.last_work[..workers]
        );
        crate::test_pass("scheduler.preemption");
        crate::test_pass("user.syscall");
        assert_eq!(test.faults, ALL_FAULTS);
        assert!(test.after_fault[..workers].iter().all(|&count| count > 0));
        assert!(scheduler.ticks > test.faults_complete_at);
        crate::test_pass("user.isolation");
        crate::test_pass("user.cleanup");
        assert!(scheduler.ipc.sent >= abi::QUEUE_DEPTH as u64 + 3);
        crate::test_pass("ipc.exchange");
        assert!(scheduler.ipc.rejected >= 6);
        crate::test_pass("ipc.capabilities");
        assert!(scheduler.ipc.blocked > 0 && scheduler.ipc.blocked == scheduler.ipc.woken);
        crate::log!(
            "IPC sent={} blocked={} woken={} rejected={}",
            scheduler.ipc.sent,
            scheduler.ipc.blocked,
            scheduler.ipc.woken,
            scheduler.ipc.rejected
        );
        crate::test_pass("ipc.blocking");
        assert!(scheduler.ipc.timed_out > 0);
        crate::test_pass("ipc.deadline");
        assert_eq!(scheduler.ipc.cancelled, 1);
        crate::test_pass("ipc.cancel");
        crate::test_pass("user.ramfs");
        assert_eq!(test.service_faults, 2);
        assert_eq!(scheduler.ipc.notified, 2);
        crate::test_pass("recovery.fault_notification");
        crate::test_pass("recovery.restart");
        crate::test_pass("recovery.continuity");
        crate::test_pass("recovery.restart_limit");
        let mask = (1 << scheduler.cpu_count) - 1;
        assert_eq!(
            test.cpu_mask, mask,
            "every scheduler CPU must execute Ring 3 workers"
        );
        if scheduler.cpu_count > 1 {
            assert!(
                test.overlaps > 0,
                "workers did not overlap on separate CPUs"
            );
        }
        assert!(
            scheduler.cpus[..scheduler.cpu_count]
                .iter()
                .all(|cpu| cpu.ticks > 0)
        );
        crate::log!(
            "SMP user cpus={} mask={:#x} overlap={}",
            scheduler.cpu_count,
            test.cpu_mask,
            test.overlaps
        );
        crate::test_pass("scheduler.smp");
    }
}

impl Scheduler {
    fn spawn(&mut self, name: &'static str, role: Role, argument: u64) -> Result<usize, i64> {
        let slot = self
            .processes
            .iter()
            .position(Option::is_none)
            .ok_or(error::NO_MEMORY)?;
        if self.next_pid > i64::MAX as u64 {
            return Err(error::NO_MEMORY);
        }
        let (space, rip) = self
            .memory
            .load_image(boot::program(name))
            .map_err(|failure| {
                crate::log!("PROC load failed program={name} reason={failure:?}");
                error::NO_MEMORY
            })?;
        let pid = self.next_pid;
        self.next_pid += 1;
        self.trace.push(self.ticks, Event::Spawn, pid, 0);
        let regs = Context::user(rip, abi::STACK_TOP - 8, argument);
        crate::log!("PROC start pid={} program={} entry={:#x}", pid, name, rip);
        self.processes[slot] = Some(Process {
            name,
            pid,
            role,
            regs,
            space,
            ticks: 0,
            affinity: None,
            caps: Table::new(),
            waiting: None,
            monitor: None,
        });
        Ok(slot)
    }

    fn grant(&mut self, slot: usize, capability: Capability) -> Result<u64, i64> {
        let entry = self.processes[slot].as_mut().unwrap().caps.free_slot()?;
        if self.next_handle > i64::MAX as u64 {
            return Err(error::NO_MEMORY);
        }
        let handle = self.next_handle;
        self.next_handle += 1;
        *entry = Some((handle, capability));
        Ok(handle)
    }

    fn delegated(&mut self, slot: usize, capability: Capability) -> Result<u64, i64> {
        let handle = self.grant(slot, capability)?;
        if let Object::Endpoint(endpoint) = capability.object {
            self.ipc.retain(endpoint);
        }
        Ok(handle)
    }

    fn get(&self, slot: usize, handle: u64) -> Result<Capability, i64> {
        self.processes[slot].as_ref().unwrap().caps.get(handle)
    }

    fn create_endpoint(&mut self, slot: usize, kind: u64) -> Result<i64, i64> {
        let pid = self.processes[slot].as_ref().unwrap().pid;
        let rights = match kind {
            0 => rights::SEND | rights::RECEIVE | rights::DELEGATE | rights::CANCEL,
            1 => rights::MONITOR | rights::RECEIVE | rights::DELEGATE | rights::CANCEL,
            _ => return Err(error::INVALID),
        };
        let endpoint = self.ipc.create(pid, kind == 1)?;
        let capability = Capability {
            object: Object::Endpoint(endpoint),
            rights,
        };
        match self.grant(slot, capability) {
            Ok(handle) => Ok(handle as i64),
            Err(error) => {
                self.ipc.release(endpoint);
                Err(error)
            }
        }
    }

    fn release_cap(&mut self, capability: Capability) {
        if let Object::Endpoint(endpoint) = capability.object {
            self.ipc.release(endpoint);
        }
    }

    fn close(&mut self, slot: usize, handle: u64) -> Result<i64, i64> {
        let capability = self.processes[slot].as_mut().unwrap().caps.remove(handle)?;
        self.release_cap(capability);
        Ok(0)
    }

    fn child(&mut self, slot: usize, handle: u64, pointer: u64, count: u64) -> Result<i64, i64> {
        let cap = self.get(slot, handle)?;
        let program = cap.program()?;
        cap.with_right(rights::SPAWN)?;
        if count > abi::MAX_GRANTS as u64 {
            return Err(error::INVALID);
        }
        let length = 8 + count as usize * 16;
        let mut bytes = [0u8; 8 + abi::MAX_GRANTS * 16];
        let parent = self.processes[slot].as_ref().unwrap();
        self.memory
            .copy_from_user(&parent.space, pointer, &mut bytes[..length])
            .map_err(|_| error::FAULT)?;
        let mut grants = [None; abi::MAX_GRANTS];
        let monitor_handle = u64::from_le_bytes(bytes[..8].try_into().unwrap());
        let monitor = if monitor_handle == 0 {
            None
        } else {
            let cap = self.get(slot, monitor_handle)?;
            let endpoint = cap.endpoint()?;
            cap.with_right(rights::MONITOR)?;
            Some(endpoint)
        };
        for (index, grant) in bytes[8..length].chunks_exact(16).enumerate() {
            let handle = u64::from_le_bytes(grant[..8].try_into().unwrap());
            let rights = u64::from_le_bytes(grant[8..].try_into().unwrap());
            grants[index] = Some(self.get(slot, handle)?.attenuate(rights)?);
        }
        if self.next_handle > i64::MAX as u64 + 1 - count {
            return Err(error::NO_MEMORY);
        }
        if let Some(endpoint) = monitor {
            self.ipc.reserve_notice(endpoint)?;
        }
        let child = match self.spawn(program.name(), Role::Program, 0) {
            Ok(child) => child,
            Err(error) => {
                if let Some(endpoint) = monitor {
                    self.ipc.cancel_notice(endpoint);
                }
                return Err(error);
            }
        };
        let mut args = [0; abi::MAX_GRANTS];
        for (index, cap) in grants.into_iter().flatten().enumerate() {
            args[index] = self.delegated(child, cap).expect("preflighted child cap");
        }
        let process = self.processes[child].as_mut().unwrap();
        [
            process.regs.rdi,
            process.regs.rsi,
            process.regs.rdx,
            process.regs.rcx,
            process.regs.r8,
            process.regs.r9,
        ] = args;
        process.monitor = monitor;
        Ok(process.pid as i64)
    }

    fn send(&mut self, slot: usize, handle: u64, tag: u64, value: u64) -> Result<i64, i64> {
        let cap = self.get(slot, handle)?;
        let endpoint = cap.endpoint()?;
        cap.with_right(rights::SEND)?;
        let sender = self.processes[slot].as_ref().unwrap().pid;
        self.ipc.push(endpoint, Message { sender, tag, value })?;
        self.trace.push(self.ticks, Event::Send, sender, tag);
        self.wake(endpoint);
        Ok(0)
    }

    fn receive(&mut self, slot: usize, frame: &Context) -> Result<Option<i64>, i64> {
        let cap = self.get(slot, frame.rdi)?;
        let endpoint = cap.endpoint()?;
        cap.with_right(rights::RECEIVE)?;
        let (block, deadline) = if frame.rax == call::RECEIVE_UNTIL {
            (true, Some(frame.rdx))
        } else {
            if frame.rdx > 1 {
                return Err(error::INVALID);
            }
            (frame.rdx == 1, None)
        };
        let pointer = frame.rsi;
        let process = self.processes[slot].as_mut().unwrap();
        self.memory
            .check_user_write(&process.space, pointer, abi::MESSAGE_BYTES)
            .map_err(|_| error::FAULT)?;
        match self.ipc.front(endpoint) {
            Ok(message) => {
                self.memory
                    .copy_to_user(&process.space, pointer, &message.bytes())
                    .map_err(|_| error::FAULT)?;
                self.ipc.pop(endpoint);
                self.trace
                    .push(self.ticks, Event::Receive, process.pid, message.tag);
                Ok(Some(0))
            }
            Err(error::AGAIN) if block => {
                if deadline.is_some_and(|deadline| self.ticks >= deadline) {
                    return Err(error::TIMED_OUT);
                }
                self.ipc.blocked += 1;
                process.regs = *frame;
                process.waiting = Some(Pending {
                    endpoint,
                    pointer,
                    deadline,
                });
                Ok(None)
            }
            Err(error) => Err(error),
        }
    }

    fn complete_wait(process: &mut Process, result: i64) {
        process.waiting = None;
        process.regs.rax = result as u64;
    }

    fn cancel_receive(&mut self, slot: usize, handle: u64, pid: u64) -> Result<i64, i64> {
        let cap = self.get(slot, handle)?;
        let endpoint = cap.endpoint()?;
        cap.with_right(rights::CANCEL)?;
        let target = self
            .processes
            .iter_mut()
            .flatten()
            .find(|process| {
                process.pid == pid
                    && process
                        .waiting
                        .is_some_and(|wait| wait.endpoint == endpoint)
            })
            .ok_or(error::AGAIN)?;
        Self::complete_wait(target, error::CANCELLED);
        self.ipc.woken += 1;
        self.ipc.cancelled += 1;
        Ok(0)
    }

    fn wake(&mut self, endpoint: usize) {
        for process in self.processes.iter_mut().flatten() {
            let Some(waiting) = process
                .waiting
                .filter(|waiting| waiting.endpoint == endpoint)
            else {
                continue;
            };
            let result = match self.ipc.front(endpoint) {
                Ok(message) => {
                    let copied =
                        self.memory
                            .copy_to_user(&process.space, waiting.pointer, &message.bytes());
                    if copied.is_ok() {
                        self.ipc.pop(endpoint);
                        0
                    } else {
                        error::FAULT
                    }
                }
                Err(error::AGAIN) => break,
                Err(error) => error,
            };
            Self::complete_wait(process, result);
            self.ipc.woken += 1;
            self.trace
                .push(self.ticks, Event::Wake, process.pid, result as u64);
        }
    }

    fn select(&mut self, cpu: usize, after: Option<usize>, frame: &mut Context) -> *mut Context {
        let first = after.map_or(cpu, |slot| (slot + 1) % SLOTS);
        self.cpus[cpu].current = None;
        let selected = (0..SLOTS)
            .map(|offset| (first + offset) % SLOTS)
            .find(|&slot| {
                self.processes[slot].as_ref().is_some_and(|process| {
                    process.waiting.is_none()
                        && process.affinity.is_none_or(|target| target == cpu)
                        && !self.cpus[..self.cpu_count]
                            .iter()
                            .any(|cpu| cpu.current == Some(slot))
                })
            });
        self.cpus[cpu].current = selected;
        if let Some(slot) = selected {
            let process = self.processes[slot].as_ref().unwrap();
            if Some(slot) != after {
                self.trace
                    .push(self.ticks, Event::Switch, process.pid, cpu as u64);
            }
            self.memory.activate(Some(&process.space));
            *frame = process.regs;
        } else {
            self.memory.activate(None);
            let bootstrap = if cpu == 0 && self.processes.iter().all(Option::is_none) {
                self.bootstrap.take()
            } else {
                None
            };
            *frame = bootstrap.unwrap_or_else(|| {
                Context::kernel(
                    idle_task as *const () as u64,
                    self.cpus[cpu].stacks.idle - 8,
                )
            });
        }
        // IRET reads only the local entry/idle stack after the global lock
        // is released. The selected process can never be owned twice.
        frame
    }

    fn cleanup(&mut self, slot: usize) -> Process {
        self.memory.activate(None);
        self.processes[slot].take().expect("current process exists")
    }

    fn publish_exit(&mut self, process: &Process, tag: u64) {
        if let Some(endpoint) = process.monitor {
            if self.ipc.notify(endpoint, tag, process.pid) {
                self.trace.push(self.ticks, Event::Notify, process.pid, tag);
                self.wake(endpoint);
            }
            self.ipc.release(endpoint);
        }
    }

    fn dispose(&mut self, process: Process) {
        for endpoint in self.ipc.close_owned(process.pid).into_iter().flatten() {
            self.wake(endpoint);
        }
        for cap in process.caps.drain() {
            self.release_cap(cap);
        }
        self.memory.destroy_space(process.space);
    }

    fn timer(&mut self, cpu: usize, frame: &mut Context) -> *mut Context {
        self.timer.acknowledge();
        self.cpus[cpu].ticks += 1;
        if cpu == 0 {
            self.ticks += 1;
            for process in self.processes.iter_mut().flatten() {
                if process
                    .waiting
                    .and_then(|wait| wait.deadline)
                    .is_some_and(|deadline| self.ticks >= deadline)
                {
                    Self::complete_wait(process, error::TIMED_OUT);
                    self.ipc.woken += 1;
                    self.ipc.timed_out += 1;
                }
            }
        }
        let Some(slot) = self.cpus[cpu].current else {
            return self.select(cpu, None, frame);
        };
        assert!(
            frame.is_user(),
            "timer interrupted kernel outside the idle context"
        );
        let process = self.processes[slot].as_mut().unwrap();
        process.ticks += 1;
        process.regs = *frame;
        #[cfg(feature = "guest-test")]
        if let Role::Worker(index) = process.role {
            self.sample_worker(cpu, index, frame.r12);
            if self.test.draining {
                let process = self.cleanup(slot);
                self.dispose(process);
            }
        }
        self.select(cpu, Some(slot), frame)
    }

    #[cfg(feature = "guest-test")]
    fn sample_worker(&mut self, cpu: usize, index: usize, work: u64) {
        if work > self.test.last_work[index] {
            self.test.last_work[index] = work;
            self.test.progress[index] += 1;
            self.test.cpu_mask |= 1 << cpu;
            if self.test.faults == ALL_FAULTS {
                self.test.after_fault[index] += 1;
            }
            if self.cpus[..self.cpu_count].iter().enumerate().any(|(other, state)| {
                if cpu == other {
                    return false;
                }
                state.current.and_then(|slot| self.processes[slot].as_ref())
                    .is_some_and(|p| matches!(p.role, Role::Worker(worker) if self.test.progress[worker] > 0))
            }) {
                self.test.overlaps += 1;
            }
        }
        let workers = self.cpu_count.max(2);
        if self.test.faults == ALL_FAULTS
            && self.ticks >= self.test.faults_complete_at + 4
            && self.init_exit == Some(0)
            && self
                .processes
                .iter()
                .flatten()
                .all(|p| matches!(p.role, Role::Worker(_)))
            && self.test.progress[..workers]
                .iter()
                .all(|&count| count >= 2)
            && (self.cpu_count == 1 || self.test.overlaps > 0)
        {
            // Each running worker retires on its own CPU after switching
            // off its CR3. Ready workers are allowed a final timer slice.
            self.test.draining = true;
        }
    }

    fn device_call(&mut self, slot: usize, frame: &Context) -> Result<i64, i64> {
        let cap = self.get(slot, frame.rdi)?;
        let process = self.processes[slot].as_ref().unwrap();
        let mut buffer = [0; abi::storage::SECTOR_BYTES];
        match frame.rax {
            call::CONSOLE_READ => {
                cap.device(Device::Console, rights::READ)?;
                crate::serial::read_byte()
                    .map(i64::from)
                    .ok_or(error::AGAIN)
            }
            call::CONSOLE_WRITE => {
                cap.device(Device::Console, rights::WRITE)?;
                if frame.rdx > abi::TEXT_LIMIT as u64 {
                    return Err(error::INVALID);
                }
                let output = &mut buffer[..frame.rdx as usize];
                self.memory
                    .copy_from_user(&process.space, frame.rsi, output)
                    .map_err(|_| error::FAULT)?;
                crate::serial::console(output);
                Ok(frame.rdx as i64)
            }
            call::CONSOLE_READY => {
                cap.device(Device::Console, rights::READ | rights::WRITE)?;
                if self.console_ready {
                    return Err(error::INVALID);
                }
                self.console_ready = true;
                crate::log!("PROC console pid={} cpl={}", process.pid, frame.cs & 3);
                self.trace.export();
                crate::log!("BOOT ready");
                Ok(0)
            }
            call::BLOCK_READ | call::BLOCK_WRITE => {
                let read = frame.rax == call::BLOCK_READ;
                cap.device(
                    Device::Disk,
                    if read { rights::READ } else { rights::WRITE },
                )?;
                if frame.rsi >= abi::storage::SECTORS {
                    return Err(error::INVALID);
                }
                let disk = self.disk.as_ref().ok_or(error::NO_DEVICE)?;
                if read {
                    self.memory
                        .check_user_write(&process.space, frame.rdx, buffer.len())
                        .map_err(|_| error::FAULT)?;
                    disk.read(frame.rsi, &mut buffer).map_err(|_| error::IO)?;
                    self.memory
                        .copy_to_user(&process.space, frame.rdx, &buffer)
                        .map_err(|_| error::FAULT)?;
                } else {
                    self.memory
                        .copy_from_user(&process.space, frame.rdx, &mut buffer)
                        .map_err(|_| error::FAULT)?;
                    disk.write(frame.rsi, &buffer).map_err(|_| error::IO)?;
                }
                Ok(0)
            }
            _ => unreachable!(),
        }
    }

    fn syscall(&mut self, cpu: usize, frame: &mut Context, slot: usize) -> *mut Context {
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
            call::CPU_COUNT => self.cpu_count as u64,
            call::WRITE => debug_write(&self.memory, process, frame.rdi, frame.rsi) as u64,
            call::YIELD => {
                frame.rax = 0;
                process.regs = *frame;
                return self.select(cpu, Some(slot), frame);
            }
            call::EXIT => {
                let process = self.cleanup(slot);
                if matches!(process.role, Role::Init) {
                    self.init_exit = Some(frame.rdi);
                }
                #[cfg(feature = "guest-test")]
                assert!(
                    matches!(process.role, Role::Init | Role::Program) && frame.rdi == 0,
                    "unexpected test process exit"
                );
                crate::log!(
                    "PROC exit pid={} status={} ticks={}",
                    process.pid,
                    frame.rdi,
                    process.ticks
                );
                self.trace
                    .push(self.ticks, Event::Exit, process.pid, frame.rdi);
                self.publish_exit(&process, lifecycle::EXIT | (frame.rdi & 0xff));
                self.dispose(process);
                return self.select(cpu, Some(slot), frame);
            }
            call::ENDPOINT => {
                let result = self.create_endpoint(slot, frame.rdi);
                self.result(slot, result)
            }
            call::SEND => {
                let result = self.send(slot, frame.rdi, frame.rsi, frame.rdx);
                self.result(slot, result)
            }
            call::CAP_CLOSE => {
                let result = self.close(slot, frame.rdi);
                self.result(slot, result)
            }
            call::CAP_DUP => {
                let result = self
                    .get(slot, frame.rdi)
                    .and_then(|cap| cap.attenuate(frame.rsi))
                    .and_then(|cap| self.delegated(slot, cap))
                    .map(|handle| handle as i64);
                self.result(slot, result)
            }
            call::SPAWN => {
                let result = self.child(slot, frame.rdi, frame.rsi, frame.rdx);
                self.result(slot, result)
            }
            call::CANCEL_RECEIVE => {
                let result = self.cancel_receive(slot, frame.rdi, frame.rsi);
                self.result(slot, result)
            }
            call::BOOT_HANDLE => {
                if matches!(process.role, Role::Init) && frame.rdi < self.boot_handles.len() as u64
                {
                    self.boot_handles[frame.rdi as usize]
                } else {
                    error::DENIED as u64
                }
            }
            call::CONSOLE_READ
            | call::CONSOLE_WRITE
            | call::CONSOLE_READY
            | call::BLOCK_READ
            | call::BLOCK_WRITE => {
                let result = self.device_call(slot, frame);
                self.result(slot, result)
            }
            call::RECEIVE | call::RECEIVE_UNTIL => match self.receive(slot, frame) {
                Ok(Some(value)) => value as u64,
                Ok(None) => return self.select(cpu, Some(slot), frame),
                Err(error) => self.result(slot, Err(error)),
            },
            _ => error::NO_SYSCALL as u64,
        };
        frame
    }

    fn result(&mut self, slot: usize, result: Result<i64, i64>) -> u64 {
        if matches!(
            result,
            Err(error::DENIED | error::WRONG_TYPE | error::INVALID_HANDLE)
        ) {
            self.ipc.rejected += 1;
            let pid = self.processes[slot].as_ref().unwrap().pid;
            self.trace.push(
                self.ticks,
                Event::Reject,
                pid,
                result.unwrap_err().unsigned_abs(),
            );
        }
        result.unwrap_or_else(|error| error) as u64
    }

    fn fault(&mut self, cpu: usize, frame: &mut Context, slot: usize) -> *mut Context {
        let address = if frame.vector == 14 {
            arch::fault_address()
        } else {
            0
        };
        let process = self.cleanup(slot);
        self.trace
            .push(self.ticks, Event::Fault, process.pid, frame.vector);
        crate::log!(
            "FAULT user pid={} program={} vector={} error={:#x} address={:#x}",
            process.pid,
            process.name,
            frame.vector,
            frame.error,
            address
        );
        #[cfg(feature = "guest-test")]
        match process.role {
            Role::Probe(probe) => {
                let (expected_address, expected_error) = match probe {
                    1 => (fixture::KERNEL_TEXT, 5),
                    2 => (fixture::PRIVATE_PAGE, 4),
                    3 => (abi::STACK_TOP - (abi::STACK_PAGES + 1) * abi::PAGE_SIZE, 4),
                    4 => (0x0040_0000, 7),
                    5 => (abi::STACK_TOP - 256, 0x15),
                    _ => unreachable!(),
                };
                assert_eq!(
                    (frame.vector, frame.error, address),
                    (14, expected_error, expected_address)
                );
                self.test.faults |= 1 << (probe - 1);
                if self.test.faults == ALL_FAULTS {
                    self.test.faults_complete_at = self.ticks;
                }
            }
            Role::Program if process.name == "service" && process.monitor.is_some() => {
                assert_eq!(frame.vector, 6);
                self.test.service_faults += 1;
            }
            _ => panic!("unexpected guest user fault"),
        }
        self.publish_exit(&process, lifecycle::FAULT | frame.vector);
        self.dispose(process);
        self.select(cpu, Some(slot), frame)
    }
}

pub fn init_secondary(cpu: usize, lapic: u32) {
    let state = SCHEDULER.lock();
    let scheduler = state
        .as_ref()
        .expect("scheduler initialized before AP startup");
    assert!((1..scheduler.cpu_count).contains(&cpu));
    assert_eq!(timer::local_id(), lapic);
    scheduler.memory.activate(None);
    let stacks = scheduler.cpus[cpu].stacks;
    arch::init_cpu(cpu, stacks.emergency);
    arch::kernel_stacks(cpu, stacks.entry, stacks.emergency);
    arch::enable_page_protection();
    arch::disable_float();
    scheduler.timer.start();
    crate::log!("SMP cpu={cpu} lapic={lapic} online");
}

pub fn enter() {
    // SAFETY: local IF is clear and this CPU's GDT, TSS and IDT are live.
    unsafe { asm!("int 0x81", clobber_abi("C")) };
}

pub fn interrupt(frame: &mut Context) -> *mut Context {
    let cpu = arch::cpu_index();
    let mut state = SCHEDULER.lock();
    let scheduler = state.as_mut().expect("scheduler initialized");
    assert!(cpu < scheduler.cpu_count);
    if frame.vector == u64::from(START_VECTOR) {
        assert!(scheduler.cpus[cpu].current.is_none() && !frame.is_user());
        if cpu == 0 {
            scheduler.bootstrap = Some(*frame);
        }
        return scheduler.select(cpu, None, frame);
    }
    if frame.vector == u64::from(timer::VECTOR) {
        return scheduler.timer(cpu, frame);
    }

    assert!(frame.is_user());
    let slot = scheduler.cpus[cpu]
        .current
        .expect("user trap without a process");
    if frame.vector == u64::from(abi::VECTOR) {
        scheduler.syscall(cpu, frame, slot)
    } else {
        scheduler.fault(cpu, frame, slot)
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

extern "C" fn idle_task() -> ! {
    arch::idle()
}
