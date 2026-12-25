use anyhow::Result;

use crate::size::human;
use crate::target::{Clean, Ctx, Scan, Target, has, run_capture};

pub struct UserJournal;

const KEEP: u64 = 200 * 1024 * 1024;

fn parse_usage(output: &str) -> Option<u64> {
    let line = output.lines().find(|line| line.contains("take up"))?;
    let value = line.split("take up").nth(1)?.split_whitespace().next()?;
    let (number, unit) = match value.chars().last()? {
        'B' => (&value[..value.len() - 1], 1u64),
        'K' => (&value[..value.len() - 1], 1024),
        'M' => (&value[..value.len() - 1], 1024 * 1024),
        'G' => (&value[..value.len() - 1], 1024 * 1024 * 1024),
        'T' => (&value[..value.len() - 1], 1024 * 1024 * 1024 * 1024),
        _ => (value, 1),
    };
    let number: f64 = number.parse().ok()?;
    Some((number * unit as f64) as u64)
}

fn usage() -> Option<u64> {
    run_capture("journalctl", &["--user", "--disk-usage"]).and_then(|out| parse_usage(&out))
}

impl Target for UserJournal {
    fn id(&self) -> &'static str {
        "user-journal"
    }

    fn name(&self) -> &'static str {
        "User systemd journal"
    }

    fn description(&self) -> &'static str {
        "Per-user systemd journal logs (keeps the most recent 200 MiB)"
    }

    fn category(&self) -> crate::target::Category {
        crate::target::Category::Logs
    }

    fn tags(&self) -> &'static [&'static str] {
        &["systemd"]
    }

    fn scan(&self, _ctx: &Ctx) -> Result<Scan> {
        if !has("journalctl") {
            return Ok(Scan::default());
        }
        let Some(bytes) = usage() else {
            return Ok(Scan::default());
        };
        let reclaimable = bytes.saturating_sub(KEEP);
        Ok(Scan {
            bytes:   reclaimable,
            details: vec![format!("user journal usage: {} (keeps 200 MiB)", human(bytes))],
        })
    }

    fn clean(&self, ctx: &Ctx, apply: bool) -> Result<Clean> {
        let vacuum = match ctx.older_than {
            Some(duration) => format!("--vacuum-time={}s", duration.as_secs()),
            None => "--vacuum-size=200M".to_string(),
        };
        if !has("journalctl") {
            return Ok(Clean {
                freed:   0,
                actions: vec!["journalctl not available (systemd is not in use)".into()],
            });
        }
        let Some(before) = usage() else {
            return Ok(Clean {
                freed:   0,
                actions: vec!["user systemd journal is not available".into()],
            });
        };
        let reclaimable = before.saturating_sub(KEEP);
        if reclaimable == 0 {
            return Ok(Clean {
                freed:   0,
                actions: vec![format!("user journal is {} (within 200 MiB limit)", human(before))],
            });
        }

        if !apply {
            return Ok(Clean {
                freed:   if ctx.older_than.is_some() { before } else { reclaimable },
                actions: vec![
                    "would run: journalctl --user --rotate".into(),
                    format!("would run: journalctl --user {vacuum}"),
                ],
            });
        }

        let rotate =
            std::process::Command::new("journalctl").args(["--user", "--rotate"]).status()?;
        let vacuum_status =
            std::process::Command::new("journalctl").args(["--user", &vacuum]).status()?;
        let after = usage().unwrap_or(before);
        let freed = before.saturating_sub(after);
        Ok(Clean {
            freed,
            actions: vec![
                format!("ran: journalctl --user --rotate ({rotate})"),
                format!("ran: journalctl --user {vacuum} ({vacuum_status})"),
            ],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_journal_disk_usage() {
        assert_eq!(
            parse_usage("Archived and active journals take up 8M in the file system."),
            Some(8 * 1024 * 1024)
        );
        assert_eq!(
            parse_usage("Archived and active journals take up 512K in the file system."),
            Some(524_288)
        );
        assert_eq!(parse_usage("unexpected output"), None);
    }
}
