use core::fmt::{self, Write};

use crate::arch::{in8, out8};

const COM1: u16 = 0x3f8;

pub fn init() {
    out8(COM1 + 1, 0);
    out8(COM1 + 3, 0x80);
    out8(COM1, 1);
    out8(COM1 + 1, 0);
    out8(COM1 + 3, 3);
    out8(COM1 + 2, 0xc7);
    out8(COM1 + 4, 0x0b);
    // Firmware may leave its final terminal control sequence unterminated.
    write_byte(b'\r');
    write_byte(b'\n');
}

fn write_byte(byte: u8) {
    // A wedged or absent UART must not wedge the panic or interrupt path.
    for _ in 0..100_000 {
        if in8(COM1 + 5) & 0x20 != 0 {
            out8(COM1, byte);
            break;
        }
        core::hint::spin_loop();
    }
}

struct Serial(usize);

impl Write for Serial {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        for byte in text.bytes().take(self.0) {
            if byte == b'\n' {
                write_byte(b'\r');
            }
            write_byte(byte);
            self.0 -= 1;
        }
        Ok(())
    }
}

pub fn line(args: fmt::Arguments<'_>) {
    let _ = Serial(1024).write_fmt(args);
    write_byte(b'\r');
    write_byte(b'\n');
}

#[macro_export]
macro_rules! log {
    ($($arg:tt)*) => { $crate::serial::line(format_args!($($arg)*)) };
}
