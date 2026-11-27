#![no_std]
#![no_main]

use libbrizna::{
    abi::{Message, ramfs::*},
    exit, receive, send,
};

#[derive(Clone, Copy, Default)]
struct File {
    name: u64,
    words: [u64; WORDS],
    length: usize,
}

struct Files([Option<File>; FILES]);

impl Files {
    fn apply(&mut self, request: Message) -> Result<u64, u64> {
        let operation = request.tag & 0xff;
        let file = ((request.tag >> 8) & 0xff) as usize;
        let word = ((request.tag >> 16) & 0xff) as usize;
        if request.tag >> 24 != 0 {
            return Err(INVALID);
        }
        let value = request.value;
        let lookup = |files: &Self| {
            files
                .0
                .iter()
                .position(|entry| entry.is_some_and(|entry| entry.name == value))
        };
        match operation {
            CREATE => {
                if value == 0 {
                    return Err(INVALID);
                }
                if lookup(self).is_some() {
                    return Err(EXISTS);
                }
                let index = self.0.iter().position(Option::is_none).ok_or(FULL)?;
                self.0[index] = Some(File {
                    name: value,
                    ..File::default()
                });
                Ok(index as u64)
            }
            LOOKUP => lookup(self).map(|index| index as u64).ok_or(MISSING),
            LIST => self
                .0
                .get(file)
                .ok_or(INVALID)?
                .map(|entry| entry.name)
                .ok_or(MISSING),
            REMOVE => self
                .0
                .get_mut(file)
                .ok_or(INVALID)?
                .take()
                .map(|_| 0)
                .ok_or(MISSING),
            READ | WRITE => {
                let entry = self
                    .0
                    .get_mut(file)
                    .ok_or(INVALID)?
                    .as_mut()
                    .ok_or(MISSING)?;
                if word >= WORDS {
                    return Err(INVALID);
                }
                if operation == READ {
                    if word >= entry.length {
                        return Err(MISSING);
                    }
                    Ok(entry.words[word])
                } else {
                    entry.words[word] = value;
                    entry.length = entry.length.max(word + 1);
                    Ok(8)
                }
            }
            STOP => Ok(0),
            _ => Err(INVALID),
        }
    }
}

#[unsafe(no_mangle)]
extern "C" fn _start(request: u64, reply: u64) -> ! {
    let mut files = Files([None; FILES]);
    loop {
        let message = receive(request, true).unwrap();
        let (status, value) = match files.apply(message) {
            Ok(value) => (OK, value),
            Err(status) => (status, 0),
        };
        send(reply, status, value).unwrap();
        if message.tag == STOP {
            exit(0);
        }
    }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    exit(255)
}
