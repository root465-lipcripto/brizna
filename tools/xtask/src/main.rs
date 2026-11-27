mod session;
mod smp;
mod trace;

use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus},
    thread,
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const LIMINE_URL: &str =
    "https://github.com/limine-bootloader/limine/releases/download/v12.11.1/limine-binary.tar.gz";
const LIMINE_SHA: &str = "953aba25c23abc6d6b4e85e20ec8b9f3a8605450a26997103fa3fddf00e658e6";
const BOOT_TESTS: &[&str] = &[
    "boot.entry",
    "boot.protocol",
    "boot.tables",
    "boot.breakpoint",
    "memory.frames",
    "memory.heap",
    "memory.paging",
    "memory.kernel_guards",
    "scheduler.preemption",
    "user.syscall",
    "user.isolation",
    "user.cleanup",
    "ipc.exchange",
    "ipc.capabilities",
    "ipc.blocking",
    "ipc.deadline",
    "ipc.cancel",
    "user.ramfs",
    "recovery.fault_notification",
    "recovery.restart",
    "recovery.continuity",
    "recovery.restart_limit",
    "scheduler.smp",
    "boot.ready",
];

struct Project {
    root: PathBuf,
    out: PathBuf,
}

impl Project {
    fn new() -> Result<Self> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .canonicalize()?;
        let out = root.join("target/brizna");
        Ok(Self { root, out })
    }

    fn tool(&self, name: &str) -> Command {
        let host = self.root.join(".local/host/usr");
        let local = host.join("bin").join(name);
        if local.is_file() {
            let mut command = Command::new(local);
            let libraries = host.join("lib64");
            let mut paths = vec![libraries];
            if let Some(existing) = env::var_os("LD_LIBRARY_PATH") {
                paths.extend(env::split_paths(&existing));
            }
            command.env(
                "LD_LIBRARY_PATH",
                env::join_paths(paths).expect("valid library paths"),
            );
            return command;
        }
        Command::new(name)
    }

    fn doctor(&self) -> Result<()> {
        for (name, flag) in [
            ("rustc", "--version"),
            ("cargo", "--version"),
            ("qemu-system-x86_64", "--version"),
            ("xorriso", "-version"),
            ("curl", "--version"),
            ("sha256sum", "--version"),
            ("tar", "--version"),
        ] {
            checked(self.tool(name).arg(flag))?;
        }
        println!("OVMF {}", self.firmware()?.display());
        println!("KVM device present: {}", Path::new("/dev/kvm").exists());
        Ok(())
    }

    fn build(&self, test: bool) -> Result<PathBuf> {
        let artifact_dir = self.out.join(if test { "guest-test" } else { "normal" });
        fs::create_dir_all(&artifact_dir)?;
        let build_dir = artifact_dir.join("cargo");
        let mut cargo = Command::new(env!("CARGO"));
        cargo.current_dir(&self.root).args([
            "build",
            "--locked",
            "--release",
            "--target",
            "x86_64-unknown-none",
            "-p",
            "brizna",
        ]);
        cargo.arg("--target-dir").arg(&build_dir);
        if test {
            cargo.args(["--features", "guest-test"]);
        }
        checked(&mut cargo)?;
        let mut users = Command::new(env!("CARGO"));
        users.current_dir(&self.root).args([
            "build",
            "--locked",
            "--release",
            "--target",
            "x86_64-unknown-none",
            "-p",
            "brizna-user",
        ]);
        users.arg("--target-dir").arg(&build_dir);
        checked(&mut users)?;
        for name in program_names(test) {
            fs::copy(
                build_dir.join("x86_64-unknown-none/release").join(name),
                artifact_dir.join(format!("{name}.elf")),
            )?;
        }
        let elf = artifact_dir.join("brizna.elf");
        fs::copy(build_dir.join("x86_64-unknown-none/release/brizna"), &elf)?;
        Ok(elf)
    }

    fn bootloader(&self) -> Result<PathBuf> {
        let cache = self.out.join("limine-v12.11.1");
        fs::create_dir_all(&cache)?;
        let archive = cache.join("limine-binary.tar.gz");
        if !archive.exists() {
            let local = self.root.join(".local/downloads/limine-binary.tar.gz");
            let partial = cache.join("limine-binary.tar.gz.part");
            if local.is_file() {
                fs::copy(local, &partial)?;
            } else {
                checked(
                    self.tool("curl")
                        .args(["-fsSL", "--retry", "3", "--max-time", "120", LIMINE_URL])
                        .arg("-o")
                        .arg(&partial),
                )?;
            }
            self.verify_archive(&partial)?;
            fs::rename(partial, &archive)?;
        }
        self.verify_archive(&archive)?;
        checked(
            self.tool("tar")
                .arg("-xzf")
                .arg(&archive)
                .arg("-C")
                .arg(&cache)
                .args([
                    "limine-binary/limine-uefi-cd.bin",
                    "limine-binary/BOOTX64.EFI",
                    "limine-binary/LICENSE",
                    "limine-binary/3RDPARTY.md",
                ]),
        )?;
        Ok(cache.join("limine-binary"))
    }

    fn verify_archive(&self, path: &Path) -> Result<()> {
        let output = self.tool("sha256sum").arg(path).output()?;
        if output.status.success()
            && output
                .stdout
                .starts_with(format!("{LIMINE_SHA} ").as_bytes())
        {
            return Ok(());
        }
        Err(format!("Limine archive checksum failed for {}", path.display()).into())
    }

    fn image(&self, test: bool) -> Result<PathBuf> {
        let elf = self.build(test)?;
        let loader = self.bootloader()?;
        let artifact_dir = elf.parent().expect("ELF is inside artifact directory");
        let tree = artifact_dir.join("iso-root");
        if tree.exists() {
            fs::remove_dir_all(&tree)?;
        }
        fs::create_dir_all(tree.join("boot/limine"))?;
        fs::create_dir_all(tree.join("EFI/BOOT"))?;
        fs::copy(
            loader.join("BOOTX64.EFI"),
            tree.join("EFI/BOOT/BOOTX64.EFI"),
        )?;
        fs::copy(&elf, tree.join("boot/brizna.elf"))?;
        let mut config = fs::read_to_string(self.root.join("boot/limine.conf"))?;
        for name in program_names(test) {
            use std::fmt::Write as _;
            fs::copy(
                artifact_dir.join(format!("{name}.elf")),
                tree.join(format!("boot/{name}.elf")),
            )?;
            writeln!(
                config,
                "    module_path: boot():/boot/{name}.elf\n    module_string: {name}"
            )?;
        }
        fs::write(tree.join("boot/limine/limine.conf"), config)?;
        fs::copy(
            loader.join("limine-uefi-cd.bin"),
            tree.join("boot/limine/limine-uefi-cd.bin"),
        )?;
        fs::copy(loader.join("LICENSE"), tree.join("boot/limine/LICENSE"))?;
        fs::copy(
            loader.join("3RDPARTY.md"),
            tree.join("boot/limine/3RDPARTY.md"),
        )?;
        let image = artifact_dir.join("brizna.iso");
        let partial = artifact_dir.join("brizna.iso.part");
        checked(
            self.tool("xorriso")
                .args([
                    "-as",
                    "mkisofs",
                    "-R",
                    "-J",
                    "-V",
                    "BRIZNA",
                    "--efi-boot",
                    "boot/limine/limine-uefi-cd.bin",
                    "-no-emul-boot",
                    "-efi-boot-part",
                    "--efi-boot-image",
                    "--protective-msdos-label",
                    "-o",
                ])
                .arg(&partial)
                .arg(&tree),
        )?;
        fs::rename(partial, &image)?;
        println!("{}", image.display());
        Ok(image)
    }

    fn firmware(&self) -> Result<PathBuf> {
        if let Some(value) = env::var_os("BRIZNA_OVMF") {
            let path = PathBuf::from(value);
            if path.is_file() {
                return Ok(path.canonicalize()?);
            }
            return Err(format!(
                "BRIZNA_OVMF does not identify a firmware image: {}",
                path.display()
            )
            .into());
        }
        [
            self.root
                .join(".local/host/usr/share/edk2/ovmf/OVMF_CODE.fd"),
            PathBuf::from("/usr/share/OVMF/OVMF_CODE_4M.fd"),
            PathBuf::from("/usr/share/OVMF/OVMF_CODE.fd"),
            PathBuf::from("/usr/share/edk2/ovmf/OVMF_CODE.fd"),
        ]
        .into_iter()
        .find(|path| path.is_file())
        .ok_or_else(|| "OVMF not found. Set BRIZNA_OVMF to an OVMF_CODE firmware image.".into())
    }

    fn qemu(&self, image: &Path) -> Result<Command> {
        let machine = env::var("BRIZNA_ACCEL").unwrap_or_else(|_| "tcg".into());
        let cpu = match machine.as_str() {
            "tcg" => "qemu64",
            "kvm" => "host",
            _ => return Err("BRIZNA_ACCEL must be tcg or kvm".into()),
        };
        let memory = env::var("BRIZNA_MEMORY").unwrap_or_else(|_| "192".into());
        let mib: u32 = memory.parse()?;
        if !(64..=4096).contains(&mib) {
            return Err("BRIZNA_MEMORY must be between 64 and 4096 MiB".into());
        }
        let cpus = smp::configured_cpus()?.to_string();
        let mut command = self.tool("qemu-system-x86_64");
        let roms = self.root.join(".local/host/usr/share/qemu");
        if roms.is_dir() {
            command.arg("-L").arg(roms);
        }
        let firmware = self.firmware()?;
        let mut flash = std::ffi::OsString::from("if=pflash,format=raw,unit=0,readonly=on,file=");
        flash.push(firmware);
        command
            .args([
                "-machine",
                "pc",
                "-accel",
                &machine,
                "-cpu",
                cpu,
                "-m",
                &memory,
                "-smp",
                &cpus,
                "-display",
                "none",
                "-monitor",
                "none",
                "-nic",
                "none",
                "-no-reboot",
                "-drive",
            ])
            .arg(flash)
            .arg("-cdrom")
            .arg(image)
            .args(["-boot", "d"]);
        Ok(command)
    }

    fn run(&self, debug: bool) -> Result<()> {
        let image = self.image(false)?;
        let mut qemu = self.qemu(&image)?;
        let disk = self.root.join(".local/storage.img");
        session::persistent_disk(&disk)?;
        session::attach(&mut qemu, &disk);
        qemu.args(["-serial", "stdio"]);
        if debug {
            qemu.args(["-S", "-gdb", "tcp:127.0.0.1:1234"]);
            println!("GDB listening on 127.0.0.1:1234");
        }
        checked(&mut qemu)
    }

    fn smoke(&self) -> Result<()> {
        let image = self.image(false)?;
        let serial = self.out.join("normal/serial.log");
        let mut child = self
            .qemu(&image)?
            .arg("-serial")
            .arg(serial_target(&serial))
            .spawn()?;
        let result = wait_for_normal_boot(&mut child, &serial);
        let _ = child.kill();
        let _ = child.wait();
        let log = fs::read_to_string(&serial)?;
        result?;
        smp::validate(&log, smp::configured_cpus()?, false)?;
        trace::Trace::parse(&log)?.verify_recovery()?;
        println!(
            "Normal ISO booted and completed recovery. Serial log at {}",
            serial.display()
        );
        Ok(())
    }

    fn test(&self) -> Result<()> {
        let image = self.image(true)?;
        let serial = self.out.join("guest-test/serial.log");
        let destination = serial_target(&serial);
        let mut child = self
            .qemu(&image)?
            .args([
                "-device",
                "isa-debug-exit,iobase=0xf4,iosize=0x04",
                "-serial",
            ])
            .arg(destination)
            .spawn()?;
        let status = wait(&mut child, Duration::from_secs(45));
        let log = fs::read_to_string(&serial)?;
        print!("{log}");
        let status = status?;
        println!("QEMU status {status}. Serial log at {}", serial.display());
        validate(&log, status.code(), BOOT_TESTS)?;
        smp::validate(&log, smp::configured_cpus()?, true)?;
        trace::Trace::parse(&log)?.verify_recovery()?;
        println!("{} guest assertions passed", BOOT_TESTS.len());
        Ok(())
    }
}

fn serial_target(path: &Path) -> std::ffi::OsString {
    let mut value = std::ffi::OsString::from("file:");
    value.push(path);
    value
}

fn wait_for_normal_boot(child: &mut Child, serial: &Path) -> Result<()> {
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut ready_since = None;
    while Instant::now() < deadline {
        if let Some(status) = child.try_wait()? {
            return Err(format!("normal QEMU exited unexpectedly: {status}").into());
        }
        match fs::read(serial) {
            Ok(output) => {
                let log = String::from_utf8_lossy(&output);
                let boots = log
                    .lines()
                    .filter(|line| line.starts_with("BOOT brizna "))
                    .count();
                if boots > 1
                    || log
                        .lines()
                        .any(|line| line.starts_with("PANIC") || line.starts_with("BRIZNA "))
                {
                    return Err("invalid lifecycle in normal ISO boot".into());
                }
                if boots == 1 && log.lines().any(|line| line == "BOOT ready") {
                    let start = ready_since.get_or_insert_with(Instant::now);
                    if start.elapsed() >= Duration::from_millis(200) {
                        return Ok(());
                    }
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
        thread::sleep(Duration::from_millis(25));
    }
    Err("normal ISO did not reach BOOT ready before the deadline".into())
}

fn program_names(test: bool) -> impl Iterator<Item = &'static str> {
    [
        "init",
        "peer",
        "ramfs",
        "supervisor",
        "service",
        "heartbeat",
    ]
    .into_iter()
    .chain(
        if test {
            ["worker", "probe"].as_slice()
        } else {
            ["registry", "shell", "counter", "registry-check"].as_slice()
        }
        .iter()
        .copied(),
    )
}

fn validate(log: &str, code: Option<i32>, expected: &[&str]) -> Result<()> {
    if code != Some(33) {
        return Err(format!("expected QEMU debug-exit status 33, observed {code:?}").into());
    }
    let boots = log
        .lines()
        .filter(|line| line.starts_with("BOOT brizna "))
        .count();
    if boots != 1 || log.lines().any(|line| line.starts_with("PANIC")) {
        return Err(format!("invalid guest lifecycle: {boots} kernel starts or a panic").into());
    }
    let mut records: Vec<_> = log
        .lines()
        .filter(|line| line.starts_with("BRIZNA"))
        .collect();
    if records.pop() != Some("BRIZNA DONE") || records.len() != expected.len() {
        return Err("missing completion or incorrect guest assertion count".into());
    }
    for (line, id) in records.into_iter().zip(expected) {
        if line.strip_prefix("BRIZNA PASS ") != Some(id) {
            return Err(format!("expected assertion {id}, observed {line:?}").into());
        }
    }
    Ok(())
}

fn wait(child: &mut Child, timeout: Duration) -> io::Result<ExitStatus> {
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) if start.elapsed() < timeout => thread::sleep(Duration::from_millis(25)),
            result => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(result.err().unwrap_or_else(|| {
                    io::Error::new(io::ErrorKind::TimedOut, "QEMU deadline expired")
                }));
            }
        }
    }
}

fn checked(cmd: &mut Command) -> Result<()> {
    let status = cmd.status().map_err(|error| format!("{cmd:?}: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{cmd:?} exited with {status}").into())
    }
}

fn main() -> Result<()> {
    let project = Project::new()?;
    let mut args = env::args().skip(1);
    match args.next().as_deref() {
        Some("doctor") => project.doctor(),
        Some("build") => project
            .build(false)
            .map(|elf| println!("{}", elf.display())),
        Some("image") => project.image(false).map(drop),
        Some("run") => project.run(false),
        Some("debug") => project.run(true),
        Some("test") => project.test(),
        Some("smoke") => project.smoke(),
        Some("session-test") => session::test(&project),
        Some("trace") => {
            let path = args
                .next()
                .ok_or("usage: cargo xtask trace <serial.log> [--json]")?;
            let json = match args.next().as_deref() {
                None => false,
                Some("--json") if args.next().is_none() => true,
                _ => return Err("usage: cargo xtask trace <serial.log> [--json]".into()),
            };
            let log = fs::read_to_string(path)?;
            print!("{}", trace::Trace::parse(&log)?.render(json));
            Ok(())
        }
        Some("clean") => match fs::remove_dir_all(project.out) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error.into()),
            _ => Ok(()),
        },
        _ => Err(
            "usage: cargo xtask <doctor|build|image|run|debug|test|smoke|session-test|trace|clean>"
                .into(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::validate;

    const GOOD: &str = "BOOT brizna 0.0.1\nBRIZNA PASS boot.entry\nBRIZNA DONE\n";

    #[test]
    fn accepts_verified_completion() {
        assert!(validate(GOOD, Some(33), &["boot.entry"]).is_ok());
    }

    #[test]
    fn rejects_unexpected_exit_and_missing_assertions() {
        assert!(validate(GOOD, Some(0), &["boot.entry"]).is_err());
        assert!(validate(GOOD, Some(33), &["boot.other"]).is_err());
        assert!(
            validate(
                "BOOT brizna 0.0.1\nBRIZNA DONE\n",
                Some(33),
                &["boot.entry"]
            )
            .is_err()
        );
    }

    #[test]
    fn rejects_panic_reboot_and_duplicate_records() {
        for line in [
            "PANIC failure",
            "BOOT brizna 0.0.1",
            "BRIZNA PASS boot.entry",
        ] {
            assert!(validate(&format!("{GOOD}{line}\n"), Some(33), &["boot.entry"]).is_err());
        }
    }
}
