#![no_std]
#![no_main]

use libbrizna::{
    abi::{Message, error, registry as protocol},
    exit, receive,
    registry::Connection,
    send,
};

fn inspect(connection: &Connection, token: u64) -> Result<(), i64> {
    let counter = protocol::name_key("counter").unwrap();
    for (op, value) in [
        (protocol::REGISTER, protocol::name_key("audit").unwrap()),
        (protocol::FAULT, counter),
        (protocol::STOP, counter),
        (protocol::PING, 123),
    ] {
        // A valid echo recipe and counter slot keep the requests meaningful.
        connection.request(token, op, 1, value)?;
        let reply = connection.reply(token)?;
        if (reply.tag, reply.value) != (token | protocol::DENIED, 0) {
            return Err(error::DENIED);
        }
    }
    connection.request(token, protocol::LIST, 0, 0)?;
    let Message { tag, value, .. } = connection.reply(token)?;
    match tag & 0xff {
        protocol::MISSING if value == 0 => Ok(()),
        protocol::OK if protocol::key_name(&value.to_le_bytes()).is_some() => Ok(()),
        _ => Err(error::INVALID),
    }
}

#[unsafe(no_mangle)]
extern "C" fn _start(request: u64, reply: u64, command: u64, report: u64) -> ! {
    let registry = Connection::new(request, reply);
    while let Ok(message) = receive(command, true) {
        let token = message.tag & protocol::TOKEN_MASK;
        let status = if message.tag == token && inspect(&registry, token).is_ok() {
            protocol::OK
        } else {
            protocol::INVALID
        };
        let _ = send(report, token | status, 0);
    }
    exit(0)
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    exit(255)
}
