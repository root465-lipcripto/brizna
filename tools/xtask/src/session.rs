use super::{Project, Result};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const DISK_BYTES: u64 = 2 * 1024 * 1024;
const PROMPT: &str = "brizna> ";
const DEADLINE: Duration = Duration::from_secs(30);
const REGISTRY_CHECK: &str = "\nregistry connections isolated; observer is read-only\n";

pub fn persistent_disk(path: &Path) -> Result<()> {
    fs::create_dir_all(path.parent().ok_or("disk requires a parent directory")?)?;
    match OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
    {
        Ok(file) => {
            file.set_len(DISK_BYTES)?;
            file.sync_all()?;
        }
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            let existing = fs::symlink_metadata(path)?;
            if !existing.is_file() || existing.len() != DISK_BYTES {
                return Err(
                    format!("expected a regular 2 MiB Brizna disk at {}", path.display()).into(),
                );
            }
        }
        Err(error) => return Err(error.into()),
    }
    Ok(())
}

pub fn attach(command: &mut Command, disk: &Path) {
    let escaped = disk.to_string_lossy().replace(',', ",,");
    command.arg("-drive").arg(format!(
        "file={escaped},if=ide,index=0,format=raw,cache=writeback"
    ));
}

struct Guest {
    child: Child,
    input: ChildStdin,
    output: Receiver<Vec<u8>>,
    text: String,
    used: usize,
    log: PathBuf,
}

impl Guest {
    fn start(project: &Project, iso: &Path, disk: &Path, log: PathBuf) -> Result<Self> {
        let mut command = project.qemu(iso)?;
        attach(&mut command, disk);
        let mut child = command
            .args(["-serial", "stdio"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let input = child.stdin.take().expect("stdin was piped");
        let mut serial = child.stdout.take().expect("stdout was piped");
        let (sender, output) = mpsc::channel();
        thread::spawn(move || {
            let mut buffer = [0u8; 512];
            while let Ok(count) = serial.read(&mut buffer) {
                if count == 0 || sender.send(buffer[..count].to_vec()).is_err() {
                    break;
                }
            }
        });
        let mut guest = Self {
            child,
            input,
            output,
            text: String::new(),
            used: 0,
            log,
        };
        let boot = guest.until(PROMPT, DEADLINE)?;
        require(&boot, "DEVICE ata=ready")?;
        require(&boot, " cpl=3")?;
        require(&boot, "Brizna serial shell")?;
        require(&boot, "BOOT ready")?;
        super::smp::validate(&boot, super::smp::configured_cpus()?, false)?;
        if boot.matches("BOOT brizna ").count() != 1 {
            return Err("guest shell did not start in exactly one kernel boot".into());
        }
        Ok(guest)
    }

    fn until(&mut self, marker: &str, timeout: Duration) -> Result<String> {
        let end = Instant::now() + timeout;
        loop {
            if self.text.contains("PANIC") || self.text.matches("BOOT brizna ").count() > 1 {
                return Err(format!("guest lifecycle failed; see {}", self.log.display()).into());
            }
            if let Some(offset) = self.text[self.used..].find(marker) {
                let next = self.used + offset + marker.len();
                let result = self.text[self.used..next].replace('\r', "");
                self.used = next;
                return Ok(result);
            }
            let remaining = end.saturating_duration_since(Instant::now());
            let chunk = self.output.recv_timeout(remaining).map_err(|error| {
                format!(
                    "waiting for {marker:?}: {error}; see {}",
                    self.log.display()
                )
            })?;
            self.text.push_str(&String::from_utf8_lossy(&chunk));
        }
    }

    fn type_line(&mut self, line: &str) -> Result<()> {
        writeln!(self.input, "{line}")?;
        self.input.flush()?;
        Ok(())
    }

    fn command(&mut self, line: &str) -> Result<String> {
        self.type_line(line)?;
        self.until(PROMPT, DEADLINE)
    }

    fn exit_shell(&mut self) -> Result<()> {
        self.type_line("exit")?;
        self.until("interactive shell exited", DEADLINE).map(drop)
    }
}

impl Drop for Guest {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        while let Ok(chunk) = self.output.recv_timeout(Duration::from_millis(100)) {
            self.text.push_str(&String::from_utf8_lossy(&chunk));
        }
        let _ = fs::write(&self.log, &self.text);
    }
}

fn require(output: &str, expected: &str) -> Result<()> {
    if output.contains(expected) {
        Ok(())
    } else {
        Err(format!("expected {expected:?} in console response {output:?}").into())
    }
}

fn pid(output: &str, service: &str) -> Result<u64> {
    let prefix = format!("{service} pid=");
    let line = output
        .lines()
        .find_map(|line| line.strip_prefix(&prefix))
        .ok_or_else(|| format!("{service} is not online in {output:?}"))?;
    Ok(line
        .split_ascii_whitespace()
        .next()
        .ok_or("missing PID")?
        .parse()?)
}

pub fn test(project: &Project) -> Result<()> {
    let iso = project.image(false)?;
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let logs = project.out.join("session-test").join(stamp.to_string());
    fs::create_dir_all(&logs)?;
    let disk = logs.join("test-disk.img");
    persistent_disk(&disk)?;

    {
        let mut guest = Guest::start(project, &iso, &disk, logs.join("1-session.log"))?;
        let help = guest.command("help")?;
        require(&help, "ping NAME VALUE")?;
        require(&help, "regcheck")?;
        require(&guest.command("abi")?, "Ring 3")?;
        let cpus = super::smp::configured_cpus()?;
        require(
            &guest.command("cpus")?,
            &format!("\n{cpus} logical CPUs online\n"),
        )?;
        let initial = guest.command("services")?;
        let original = pid(&initial, "echo")?;
        let counter = pid(&initial, "counter")?;
        require(&guest.command("ping echo 41")?, "\nreply=42\n")?;
        require(&guest.command("ping counter 10")?, "\nreply=10\n")?;
        for _ in 0..3 {
            require(&guest.command("regcheck")?, REGISTRY_CHECK)?;
        }
        require(&guest.command("status audit")?, "service not found")?;
        require(&guest.command("ping counter 0")?, "\nreply=10\n")?;

        require(&guest.command("start cache echo 1")?, "\nregistered pid=")?;
        require(&guest.command("start cache echo 1")?, "already registered")?;
        require(&guest.command("stop cache")?, "\nstop requested\n")?;
        let removed = wait_service(&mut guest, "status cache", "service not found")?;
        require(&removed, "error: service not found")?;

        await_recovery(&mut guest, "registry restarted a service")?;
        let restarted = wait_service(&mut guest, "status echo", "restarts=1")?;
        let replacement = pid(&restarted, "echo")?;
        if replacement == original {
            return Err("service PID did not change after its fault".into());
        }
        require(&guest.command("ping echo 99")?, "\nreply=100\n")?;
        require(&guest.command("ping counter 1")?, "\nreply=11\n")?;
        if pid(&guest.command("status counter")?, "counter")? != counter {
            return Err("unrelated service changed PID".into());
        }
        await_recovery(&mut guest, "registry restarted a service")?;
        wait_service(&mut guest, "status echo", "restarts=2")?;
        await_recovery(&mut guest, "registry disabled a service")?;
        wait_service(&mut guest, "status echo", "echo offline restarts=2")?;
        require(&guest.command("ping echo 1")?, "service offline")?;
        require(&guest.command("regcheck")?, REGISTRY_CHECK)?;

        require(&guest.command("write memo first-generation")?, "\nstored\n")?;
        require(
            &guest.command("write memo second-generation")?,
            "\nstored\n",
        )?;
        require(&guest.command("ls")?, "\nmemo\n")?;
        require(&guest.command("cat memo")?, "\nsecond-generation\n")?;
        guest.exit_shell()?;
    }
    {
        let mut guest = Guest::start(project, &iso, &disk, logs.join("2-reboot.log"))?;
        require(&guest.command("cat memo")?, "\nsecond-generation\n")?;
        guest.exit_shell()?;
    }

    damage_latest_fixture_sector(&disk)?;
    {
        let mut guest = Guest::start(project, &iso, &disk, logs.join("3-fallback.log"))?;
        require(&guest.command("cat memo")?, "\nfirst-generation\n")?;
        require(&guest.command("rm memo")?, "\nremoved\n")?;
        guest.exit_shell()?;
    }
    {
        let mut guest = Guest::start(project, &iso, &disk, logs.join("4-deletion.log"))?;
        require(&guest.command("cat memo")?, "file not found")?;
        guest.exit_shell()?;
    }
    println!(
        "Ring 3 shell, isolated registry connections, service recovery and ATA persistence verified over four boots."
    );
    println!("Session logs at {}", logs.display());
    Ok(())
}

fn await_recovery(guest: &mut Guest, message: &str) -> Result<()> {
    let response = guest.command("fault echo")?;
    require(&response, "\nfault requested\n")?;
    if !response.contains(message) {
        guest.until(message, DEADLINE)?;
    }
    Ok(())
}

fn wait_service(guest: &mut Guest, command: &str, marker: &str) -> Result<String> {
    let until = Instant::now() + Duration::from_secs(4);
    loop {
        let response = guest.command(command)?;
        if response.contains(marker) {
            return Ok(response);
        }
        if Instant::now() >= until {
            return Err(
                format!("waiting for {marker:?}, most recent response was {response:?}").into(),
            );
        }
        thread::sleep(Duration::from_millis(30));
    }
}

fn damage_latest_fixture_sector(path: &Path) -> Result<()> {
    let mut file = File::options().read(true).write(true).open(path)?;
    let mut record = [0u8; 512];
    file.seek(SeekFrom::Start(512))?;
    file.read_exact(&mut record)?;
    if &record[..8] != b"BRIZFS01"
        || record[8..16] != 2u64.to_le_bytes()
        || &record[16..24] != b"memo\0\0\0\0"
    {
        return Err("expected generation 2 in the disposable disk fixture".into());
    }
    file.seek(SeekFrom::Start(512 + 32))?;
    file.write_all(&[record[32] ^ 0xff])?;
    file.sync_all()?;
    Ok(())
}
