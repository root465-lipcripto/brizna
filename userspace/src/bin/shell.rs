#![no_std]
#![no_main]

#[path = "shell/files.rs"]
mod files;

use core::fmt::{self, Write};
use files::Store;
use libbrizna::{
    abi::{VERSION, error, registry as protocol},
    clock, console_read, console_ready, console_write, cpu_count, endpoint, exit, receive_for,
    registry::{Connection, correlated},
    send,
};

#[derive(Clone, Copy)]
struct Console(u64);

impl Console {
    fn print(self, args: fmt::Arguments<'_>) {
        struct Line {
            bytes: [u8; 256],
            used: usize,
        }
        impl Write for Line {
            fn write_str(&mut self, text: &str) -> fmt::Result {
                let end = self.used + text.len();
                let target = self.bytes.get_mut(self.used..end).ok_or(fmt::Error)?;
                target.copy_from_slice(text.as_bytes());
                self.used = end;
                Ok(())
            }
        }
        let mut line = Line {
            bytes: [0; 256],
            used: 0,
        };
        if line.write_fmt(args).is_ok() {
            self.bytes(&line.bytes[..line.used]);
        } else {
            self.bytes(b"error: output line too long\n");
        }
    }

    fn bytes(self, bytes: &[u8]) {
        let _ = console_write(self.0, bytes);
    }
}

struct Client {
    connection: Connection,
    sequence: u32,
}

impl Client {
    fn request(&mut self, op: u64, parameter: u64, value: u64) -> Result<u64, &'static str> {
        self.sequence = self.sequence.wrapping_add(1);
        let token = protocol::token(self.sequence);
        self.connection
            .request(token, op, parameter, value)
            .map_err(|_| "registry unavailable")?;
        Ok(token)
    }

    fn call(&mut self, op: u64, parameter: u64, value: u64) -> Result<u64, &'static str> {
        let token = self.request(op, parameter, value)?;
        let reply = self
            .connection
            .reply(token)
            .map_err(|_| "registry response timed out")?;
        match reply.tag & 0xff {
            protocol::OK => Ok(reply.value),
            protocol::MISSING => Err("service not found"),
            protocol::EXISTS => Err("service already registered"),
            protocol::FULL => Err("registry or endpoint capacity exhausted"),
            protocol::OFFLINE => Err("service offline"),
            protocol::TIMEOUT => Err("service response timed out"),
            protocol::DENIED => Err("operation denied on this connection"),
            _ => Err("invalid registry request"),
        }
    }
}

struct Shell {
    console: Console,
    store: Store,
    registry: Client,
    diagnostic: (u64, u64),
}

impl Shell {
    fn execute(&mut self, line: &str) -> Result<bool, &'static str> {
        let line = line.trim_start();
        let (command, rest) = line.split_once(' ').unwrap_or((line, ""));
        let rest = rest.trim_start();
        let console = self.console;
        match command {
            "" => {}
            "help" => console.bytes(b"help | echo TEXT | uptime | cpus | abi | exit\nservices | regcheck | status NAME | start NAME echo|counter LIMIT | ping NAME VALUE | fault NAME | stop NAME\nls | cat NAME | write NAME TEXT | rm NAME\n"),
            "echo" => console.print(format_args!("{rest}\n")),
            "uptime" => console.print(format_args!("{} APIC ticks\n", clock())),
            "cpus" => console.print(format_args!("{} logical CPUs online\n", cpu_count())),
            "abi" => console.print(format_args!("Brizna ABI {VERSION} / Ring 3\n")),
            "exit" => return Ok(false),
            "ls" => self.store.list(|key| {
                let bytes = key.to_le_bytes();
                console.print(format_args!("{}\n", protocol::key_name(&bytes).unwrap()));
            }).map_err(files::Error::text)?,
            "cat" => {
                let record = self.store.read(key(rest.trim_end())?).map_err(files::Error::text)?;
                console.bytes(record.data());
                console.bytes(b"\n");
            }
            "write" => {
                let (name, text) = rest.split_once(' ').ok_or("usage: write NAME TEXT")?;
                self.store.commit(key(name)?, Some(text.as_bytes())).map_err(files::Error::text)?;
                console.bytes(b"stored\n");
            }
            "rm" => {
                self.store.commit(key(rest.trim_end())?, None).map_err(files::Error::text)?;
                console.bytes(b"removed\n");
            }
            "services" => {
                for index in 0..protocol::CAPACITY {
                    match self.registry.call(protocol::LIST, 0, index) {
                        Ok(name) => self.status(name)?,
                        Err("service not found") => {}
                        Err(error) => return Err(error),
                    }
                }
            }
            "status" => self.status(key(rest.trim_end())?)?,
            "regcheck" => {
                if !rest.trim_end().is_empty() {
                    return Err("usage: regcheck");
                }
                self.check_registry()?;
                console.bytes(b"registry connections isolated; observer is read-only\n");
            }
            "start" => {
                let mut args = rest.split_ascii_whitespace();
                let name = key(args.next().ok_or("usage: start NAME echo|counter LIMIT")?)?;
                let recipe = match args.next() {
                    Some("echo") => protocol::ECHO,
                    Some("counter") => protocol::COUNTER,
                    _ => return Err("use the echo or counter service recipe"),
                };
                let limit = args.next().and_then(|word| word.parse::<u64>().ok()).filter(|&n| n <= 3)
                    .ok_or("restart limit must be between 0 and 3")?;
                if args.next().is_some() {
                    return Err("usage: start NAME echo|counter LIMIT");
                }
                let pid = self.registry.call(protocol::REGISTER, recipe | (limit << 8), name)?;
                console.print(format_args!("registered pid={pid}\n"));
            }
            "ping" => {
                let (name, value) = rest.split_once(' ').ok_or("usage: ping NAME VALUE")?;
                let index = self.registry.call(protocol::LOOKUP, 0, key(name)?)?;
                let value = value.trim().parse::<u64>().map_err(|_| "value must be an unsigned integer")?;
                let response = self.registry.call(protocol::PING, index, value)?;
                console.print(format_args!("reply={response}\n"));
            }
            "fault" | "stop" => {
                let op = if command == "fault" { protocol::FAULT } else { protocol::STOP };
                self.registry.call(op, 0, key(rest.trim_end())?)?;
                console.bytes(if command == "fault" { b"fault requested\n" } else { b"stop requested\n" });
            }
            _ => return Err("unknown command; use help"),
        }
        Ok(true)
    }

    fn check_registry(&mut self) -> Result<(), &'static str> {
        // Keep the shell's reply pending while the observer uses the same token.
        // The two replies must go back to different endpoints.
        let token = self
            .registry
            .request(protocol::LIST, 0, protocol::CAPACITY)?;
        send(self.diagnostic.0, token, 0).map_err(|_| "registry diagnostic unavailable")?;
        let report = correlated(self.diagnostic.1, token, 160)
            .map_err(|_| "registry diagnostic timed out")?;
        let admin = self
            .registry
            .connection
            .reply(token)
            .map_err(|_| "registry response timed out")?;
        if (report.tag, report.value) != (token | protocol::OK, 0)
            || (admin.tag, admin.value) != (token | protocol::MISSING, 0)
        {
            return Err("registry diagnostic failed");
        }
        Ok(())
    }

    fn status(&mut self, key: u64) -> Result<(), &'static str> {
        let bytes = key.to_le_bytes();
        let name = protocol::key_name(&bytes).ok_or("invalid service name")?;
        let pid = self.registry.call(protocol::LIFE, 0, key)?;
        let restarts = self.registry.call(protocol::RESTARTS, 0, key)?;
        if pid == 0 {
            self.console
                .print(format_args!("{name} offline restarts={restarts}\n"));
        } else {
            self.console
                .print(format_args!("{name} pid={pid} restarts={restarts}\n"));
        }
        Ok(())
    }
}

fn key(value: &str) -> Result<u64, &'static str> {
    protocol::name_key(value).ok_or("name must contain 1-8 ASCII letters, digits, ., _ or -")
}

#[unsafe(no_mangle)]
extern "C" fn _start(
    request: u64,
    reply: u64,
    console: u64,
    disk: u64,
    diagnostic_request: u64,
    diagnostic_reply: u64,
) -> ! {
    let console = Console(console);
    let mut shell = Shell {
        console,
        store: Store(disk),
        registry: Client {
            connection: Connection::new(request, reply),
            sequence: 0,
        },
        diagnostic: (diagnostic_request, diagnostic_reply),
    };
    let idle = endpoint().unwrap();
    console_ready(console.0).unwrap();
    console.bytes(b"Brizna serial shell. Type help.\nbrizna> ");
    let mut line = [0u8; files::MAX_DATA + 16];
    let mut used = 0;
    let mut after_cr = false;
    let mut overlong = false;
    loop {
        match console_read(console.0) {
            Ok(b'\n') if after_cr => after_cr = false,
            Ok(byte @ (b'\r' | b'\n')) => {
                after_cr = byte == b'\r';
                console.bytes(b"\n");
                if overlong {
                    console.bytes(b"error: input line too long\n");
                    overlong = false;
                } else {
                    match shell.execute(core::str::from_utf8(&line[..used]).unwrap()) {
                        Ok(true) => {}
                        Ok(false) => exit(0),
                        Err(error) => console.print(format_args!("error: {error}\n")),
                    }
                }
                used = 0;
                console.bytes(b"brizna> ");
            }
            Ok(8 | 127) if used > 0 => {
                after_cr = false;
                used -= 1;
                console.bytes(b"\x08 \x08");
            }
            Ok(byte @ 0x20..=0x7e) if used < line.len() => {
                after_cr = false;
                line[used] = byte;
                used += 1;
                console.bytes(&[byte]);
            }
            Ok(0x20..=0x7e) => {
                after_cr = false;
                overlong = true;
            }
            Ok(_) => after_cr = false,
            Err(error::AGAIN) => {
                let _ = receive_for(idle, 1);
            }
            Err(_) => exit(1),
        }
    }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    exit(255)
}
