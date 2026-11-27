#![no_std]

#[cfg(target_os = "none")]
use abi::call;
pub use brizna_abi as abi;

#[cfg(target_os = "none")]
pub fn syscall(number: u64, a: u64, b: u64, c: u64) -> i64 {
    let result: i64;
    // SAFETY: the Brizna ABI preserves every general-purpose register except
    // RAX. The interrupt uses the kernel stack and may access user memory.
    unsafe {
        core::arch::asm!(
            "int 0x80",
            inlateout("rax") number => result,
            in("rdi") a,
            in("rsi") b,
            in("rdx") c,
            options(nostack)
        );
    }
    result
}

#[cfg(target_os = "none")]
pub fn write(text: &str) -> i64 {
    syscall(call::WRITE, text.as_ptr() as u64, text.len() as u64, 0)
}

#[cfg(target_os = "none")]
pub fn clock() -> u64 {
    syscall(call::CLOCK, 0, 0, 0) as u64
}

#[cfg(target_os = "none")]
pub fn exit(status: u64) -> ! {
    let _ = syscall(call::EXIT, status, 0, 0);
    // SAFETY: if the kernel violated the non-returning ABI, terminate through a real invalid opcode.
    unsafe { core::arch::asm!("ud2", options(noreturn)) }
}

#[cfg(target_os = "none")]
pub fn endpoint() -> Result<u64, i64> {
    handle_result(syscall(call::ENDPOINT, 0, 0, 0))
}

#[cfg(target_os = "none")]
pub fn monitor_endpoint() -> Result<u64, i64> {
    handle_result(syscall(call::ENDPOINT, 1, 0, 0))
}

#[cfg(target_os = "none")]
pub fn send(endpoint: u64, tag: u64, value: u64) -> Result<(), i64> {
    handle_result(syscall(call::SEND, endpoint, tag, value)).map(drop)
}

#[cfg(target_os = "none")]
pub fn receive(endpoint: u64, block: bool) -> Result<abi::Message, i64> {
    let mut words = [0u64; 3];
    let pointer = words.as_mut_ptr() as u64;
    handle_result(syscall(call::RECEIVE, endpoint, pointer, u64::from(block)))?;
    Ok(abi::Message {
        sender: words[0],
        tag: words[1],
        value: words[2],
    })
}

#[cfg(target_os = "none")]
pub fn close(handle: u64) -> Result<(), i64> {
    handle_result(syscall(call::CAP_CLOSE, handle, 0, 0)).map(drop)
}

#[cfg(target_os = "none")]
pub fn duplicate(handle: u64, rights: u64) -> Result<u64, i64> {
    handle_result(syscall(call::CAP_DUP, handle, rights, 0))
}

#[cfg(target_os = "none")]
pub fn spawn(program: u64, grants: &[(u64, u64)]) -> Result<u64, i64> {
    spawn_monitored(program, grants, 0)
}

#[cfg(target_os = "none")]
pub fn spawn_monitored(program: u64, grants: &[(u64, u64)], monitor: u64) -> Result<u64, i64> {
    if grants.len() > abi::MAX_GRANTS {
        return Err(abi::error::INVALID);
    }
    let mut words = [0u64; 1 + abi::MAX_GRANTS * 2];
    words[0] = monitor;
    for (index, &(handle, rights)) in grants.iter().enumerate() {
        words[index * 2 + 1] = handle;
        words[index * 2 + 2] = rights;
    }
    handle_result(syscall(
        call::SPAWN,
        program,
        words.as_ptr() as u64,
        grants.len() as u64,
    ))
}

#[cfg(target_os = "none")]
fn handle_result(value: i64) -> Result<u64, i64> {
    u64::try_from(value).map_err(|_| value)
}
