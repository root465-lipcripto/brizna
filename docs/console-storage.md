# Console and persistent storage

The serial shell runs in Ring 3. Its COM1 capability permits byte input
and printable output through narrow syscalls. The UART driver polls the
receive FIFO. When input is unavailable, the shell blocks on a private
endpoint with a one-tick receive deadline. Kernel diagnostics share
COM1 and can appear between commands.

The virtual disk uses the primary IDE device of QEMU's i440FX/PIIX PC.
The PIO driver identifies the ATA disk, transfers one 512-byte sector per
operation, bounds status polling and flushes the device write cache
before returning success. Device capabilities gate read and write
separately. The only exposed addresses are sectors 0 through 15. Each
transfer is staged through a bounded kernel buffer with checked user
memory. [QEMU PC machine](https://www.qemu.org/docs/master/system/i386/pc.html) ·
[ATA/ATAPI Command Set, T13](https://read.seas.harvard.edu/cs161/2020/pdf/ata-atapi-8.pdf)

`cargo xtask run` creates a private 2 MiB raw file at
`.local/storage.img` on demand and reuses it on later runs. A pre-existing
file must be a regular file with the expected length. The test harness
uses separate disposable images. The runtime uses no guest networking.
A missing virtual disk keeps the serial shell available and makes
file operations return `storage unavailable`.

## Record layout

The file-store policy runs in user space. There are eight slots, each with
two sectors. A sector holds a magic value, a 64-bit generation, an ASCII
name of up to eight bytes, a payload length, a file or deletion tag and a
CRC-32. A file holds at most 476 bytes. A new write goes to the alternate
sector and the driver flushes it before the shell acknowledges. Readers
select the newest valid generation and can fall back to the prior copy if
the new record is damaged. A deletion is a higher-generation tombstone.

The format supports the shell's flat file store. Directories, concurrent
writers, physical hardware, alternate block controllers and general-purpose
filesystems are outside its scope. CRC-32 detects damaged records and
provides no authentication. The integration test covers a corrupted
alternate sector and reboot recovery. Host power-loss behavior depends on
QEMU, its storage backend and the host filesystem.

## Shell examples

```text
help
services
status echo
start cache echo 1
ping cache 41
fault cache
write memo hello from Brizna
cat memo
ls
rm memo
```

Use Ctrl+C in the host terminal to stop QEMU. The shell's `exit` command
ends the Ring 3 shell process while the guest continues servicing registry
events.
