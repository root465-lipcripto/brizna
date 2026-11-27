#![no_std]
#![no_main]

use libbrizna::{
    abi::{error, lifecycle, rights, service},
    endpoint, exit, monitor_endpoint, receive, send, spawn, spawn_monitored, write,
};

const LIMIT: u64 = 1;

enum State {
    Starting,
    Running(u64),
    Failed,
    Restarting,
    Disabled,
}

struct Supervised {
    program: u64,
    request: u64,
    reply: u64,
    notice: u64,
    state: State,
    restarts: u64,
}

impl Supervised {
    fn start(&mut self) -> u64 {
        assert!(matches!(self.state, State::Starting | State::Restarting));
        let pid = spawn_monitored(
            self.program,
            &[(self.request, rights::RECEIVE), (self.reply, rights::SEND)],
            self.notice,
        )
        .unwrap();
        self.state = State::Running(pid);
        pid
    }

    fn ping(&self, value: u64) {
        let State::Running(pid) = self.state else {
            panic!("service is unavailable")
        };
        send(self.request, service::PING, value).unwrap();
        let response = receive(self.reply, true).unwrap();
        assert_eq!(
            (response.sender, response.tag, response.value),
            (pid, service::PONG, value + 1)
        );
    }

    fn observe_fault(&mut self) {
        let State::Running(pid) = self.state else {
            panic!("no active service")
        };
        send(self.request, service::FAIL, 0).unwrap();
        let fault = receive(self.notice, true).unwrap();
        assert_eq!(
            (fault.sender, fault.tag, fault.value),
            (0, lifecycle::FAULT | 6, pid)
        );
        assert_eq!(receive(self.reply, false), Err(error::AGAIN));
        self.state = State::Failed;
    }

    fn restart(&mut self) -> Option<u64> {
        assert!(matches!(self.state, State::Failed));
        if self.restarts == LIMIT {
            self.state = State::Disabled;
            return None;
        }
        self.restarts += 1;
        self.state = State::Restarting;
        Some(self.start())
    }
}

#[unsafe(no_mangle)]
extern "C" fn _start(service: u64, heartbeat: u64, outcome: u64) -> ! {
    let _ = write("supervisor started");
    let beat_requests = endpoint().unwrap();
    let beat_replies = endpoint().unwrap();
    let beat_pid = spawn(
        heartbeat,
        &[
            (beat_requests, rights::RECEIVE),
            (beat_replies, rights::SEND),
        ],
    )
    .unwrap();
    let heartbeat = || {
        send(beat_requests, service::HEARTBEAT, 0).unwrap();
        let pulse = receive(beat_replies, true).unwrap();
        assert_eq!((pulse.sender, pulse.tag), (beat_pid, service::PULSE));
        pulse.value
    };

    let mut managed = Supervised {
        program: service,
        request: endpoint().unwrap(),
        reply: endpoint().unwrap(),
        notice: monitor_endpoint().unwrap(),
        state: State::Starting,
        restarts: 0,
    };
    assert_eq!(send(managed.notice, 6, 0), Err(error::DENIED));
    let first = managed.start();
    managed.ping(41);
    let before = heartbeat();
    assert!(before > 0);
    let _ = write("initial service responded");

    managed.observe_fault();
    let _ = write("observed kernel notification for the terminated service");
    let replacement = managed.restart().unwrap();
    assert_ne!(first, replacement);
    managed.ping(99);
    let _ = write("replacement responded on the registered endpoints");
    let after = heartbeat();
    assert!(after > before);
    let _ = write("unrelated heartbeat advanced with its original PID");

    managed.observe_fault();
    assert!(managed.restart().is_none() && matches!(managed.state, State::Disabled));
    let _ = write("restart limit reached, service disabled");
    send(beat_requests, service::STOP, 0).unwrap();
    let stopped = receive(beat_replies, true).unwrap();
    assert_eq!((stopped.sender, stopped.tag), (beat_pid, service::STOPPED));
    send(outcome, service::RECOVERED, managed.restarts).unwrap();
    exit(0)
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    exit(255)
}
