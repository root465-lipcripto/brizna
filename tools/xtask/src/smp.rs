use std::{collections::BTreeSet, env};

use super::Result;

pub fn configured_cpus() -> Result<usize> {
    let count = env::var("BRIZNA_CPUS")
        .unwrap_or_else(|_| "2".into())
        .parse()?;
    if (1..=8).contains(&count) {
        Ok(count)
    } else {
        Err("BRIZNA_CPUS must be between 1 and 8".into())
    }
}

pub fn validate(log: &str, expected: usize, require_user: bool) -> Result<()> {
    let mut online = BTreeSet::new();
    let mut lapic_ids = BTreeSet::new();
    let mut ready = None;
    let mut user = None;
    for line in log.lines() {
        if let Some(record) = line.strip_prefix("SMP cpu=") {
            let (cpu, rest) = record.split_once(" lapic=").ok_or("malformed CPU record")?;
            let lapic = rest.strip_suffix(" online").ok_or("missing online state")?;
            if !online.insert(cpu.parse::<usize>()?) || !lapic_ids.insert(lapic.parse::<u32>()?) {
                return Err("duplicate CPU or LAPIC ID in boot output".into());
            }
        } else if let Some(count) = line.strip_prefix("SMP ready cpus=") {
            if ready.replace(count.parse::<usize>()?).is_some() {
                return Err("duplicate SMP ready record".into());
            }
        } else if let Some(record) = line.strip_prefix("SMP user cpus=") {
            let (count, rest) = record.split_once(" mask=0x").ok_or("missing CPU mask")?;
            let (mask, overlap) = rest.split_once(" overlap=").ok_or("missing CPU overlap")?;
            if user
                .replace((
                    count.parse::<usize>()?,
                    usize::from_str_radix(mask, 16)?,
                    overlap.parse::<usize>()?,
                ))
                .is_some()
            {
                return Err("duplicate SMP user record".into());
            }
        }
    }
    if ready != Some(expected) || !online.iter().copied().eq(0..expected) {
        return Err(format!("expected {expected} online CPUs; observed {online:?}").into());
    }
    if require_user {
        let (count, mask, overlap) = user.ok_or("missing Ring 3 progress record")?;
        if count != expected || mask != (1 << expected) - 1 || expected > 1 && overlap == 0 {
            return Err(
                "the guest did not show progress and overlap across the configured CPUs".into(),
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::validate;

    const STARTUP: &str =
        "BOOT brizna\nSMP cpu=1 lapic=3 online\nSMP ready cpus=2\nSMP cpu=0 lapic=0 online\n";

    #[test]
    fn accepts_ready_and_overlapping_ring3_progress() {
        assert!(validate(STARTUP, 2, false).is_ok());
        let log = format!("{STARTUP}SMP user cpus=2 mask=0x3 overlap=7\n");
        assert!(validate(&log, 2, true).is_ok());
    }

    #[test]
    fn rejects_wrong_count_duplicate_ids_and_missing_overlap() {
        assert!(validate(STARTUP, 4, false).is_err());
        assert!(validate(&STARTUP.replace("lapic=3", "lapic=0"), 2, false).is_err());
        let log = format!("{STARTUP}SMP user cpus=2 mask=0x3 overlap=0\n");
        assert!(validate(&log, 2, true).is_err());
    }
}
