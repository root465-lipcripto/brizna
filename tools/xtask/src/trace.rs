use std::fmt::Write;

type ParseError = Box<dyn std::error::Error>;

#[derive(Debug, PartialEq, Eq)]
pub struct Record<'a> {
    sequence: u64,
    tick: u64,
    event: &'a str,
    pid: u64,
    value: u64,
}

#[derive(Debug)]
pub struct Trace<'a> {
    records: Vec<Record<'a>>,
    dropped: u64,
}

impl<'a> Trace<'a> {
    pub fn parse(log: &'a str) -> Result<Self, ParseError> {
        let mut records: Vec<Record<'a>> = Vec::new();
        let mut summary = None;
        for line in log.lines().filter_map(|line| line.strip_prefix("TRACE ")) {
            if summary.is_some() {
                return Err("trace records appeared after the summary".into());
            }
            let fields: Vec<_> = line.split_ascii_whitespace().collect();
            match fields.as_slice() {
                ["SUMMARY", kept, dropped] => {
                    summary = Some((kept.parse::<usize>()?, dropped.parse()?))
                }
                [sequence, tick, event, pid, value] => {
                    if !matches!(
                        *event,
                        "boot"
                            | "spawn"
                            | "exit"
                            | "fault"
                            | "switch"
                            | "send"
                            | "receive"
                            | "wake"
                            | "notify"
                            | "reject"
                    ) {
                        return Err(format!("unknown trace event {event}").into());
                    }
                    let record = Record {
                        sequence: sequence.parse()?,
                        tick: tick.parse()?,
                        event,
                        pid: pid.parse()?,
                        value: value.parse()?,
                    };
                    if let Some(previous) = records.last()
                        && (previous.sequence.checked_add(1) != Some(record.sequence)
                            || record.tick < previous.tick)
                    {
                        return Err("noncontiguous or unordered trace".into());
                    }
                    records.push(record);
                }
                _ => return Err(format!("malformed trace record {line:?}").into()),
            }
        }
        let (kept, dropped): (usize, u64) = summary.ok_or("missing trace summary")?;
        if kept != records.len()
            || !(1..=384).contains(&kept)
            || dropped.checked_add(1) != records.first().map(|r| r.sequence)
        {
            return Err("trace summary does not match retained records".into());
        }
        Ok(Self { records, dropped })
    }

    pub fn verify_recovery(&self) -> Result<(), ParseError> {
        let faults: Vec<_> = self
            .records
            .iter()
            .filter(|r| r.event == "fault" && r.value == 6)
            .collect();
        let [first, second] = faults.as_slice() else {
            return Err("expected two service invalid-opcode faults in trace".into());
        };
        if first.pid == second.pid
            || !self.records.iter().any(|r| {
                r.event == "spawn"
                    && r.pid == second.pid
                    && (first.sequence..second.sequence).contains(&r.sequence)
            })
        {
            return Err("trace did not show a replacement process between the faults".into());
        }
        for fault in faults {
            if !self.records.iter().any(|r| {
                r.event == "notify"
                    && r.pid == fault.pid
                    && r.value == 0x206
                    && r.sequence > fault.sequence
            }) {
                return Err(format!("missing lifecycle notification for PID {}", fault.pid).into());
            }
        }
        Ok(())
    }

    pub fn render(&self, json: bool) -> String {
        let mut result = String::new();
        if json {
            write!(result, "{{\"dropped\":{},\"records\":[", self.dropped).unwrap();
            for (index, r) in self.records.iter().enumerate() {
                if index != 0 {
                    result.push(',');
                }
                write!(
                    result,
                    "{{\"sequence\":{},\"tick\":{},\"event\":\"{}\",\"pid\":{},\"value\":{}}}",
                    r.sequence, r.tick, r.event, r.pid, r.value
                )
                .unwrap();
            }
            result.push_str("]}\n");
        } else {
            writeln!(
                result,
                "{} events kept · {} overwritten",
                self.records.len(),
                self.dropped
            )
            .unwrap();
            for r in &self.records {
                writeln!(
                    result,
                    "{:>4} tick={:<5} {:<8} pid={:<4} value={}",
                    r.sequence, r.tick, r.event, r.pid, r.value
                )
                .unwrap();
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_wrapped_trace() {
        let log = "TRACE 27 12 spawn 8 0\nTRACE 28 13 fault 8 6\nTRACE SUMMARY 2 26\n";
        let trace = Trace::parse(log).unwrap();
        assert_eq!(trace.records.len(), 2);
        assert!(trace.render(true).contains("\"event\":\"fault\""));
    }

    #[test]
    fn rejects_gaps_missing_summary_and_unknown_records() {
        assert!(Trace::parse("TRACE 1 0 boot 0 0\n").is_err());
        assert!(
            Trace::parse("TRACE 1 0 boot 0 0\nTRACE 3 0 fault 1 6\nTRACE SUMMARY 2 0").is_err()
        );
        assert!(Trace::parse("TRACE 1 0 bogus 0 0\nTRACE SUMMARY 1 0").is_err());
    }
}
