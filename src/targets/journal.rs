use std::path::Path;

use anyhow::Result;

use crate::distro::Family;
use crate::size::{dir_size, human};
use crate::target::{Clean, Ctx, Scan, Target, has, privilege_command};

pub struct Journal;

const KEEP: u64 = 200 * 1024 * 1024;

impl Target for Journal {
    fn id(&self) -> &'static str {
        "journal"
    }

    fn name(&self) -> &'static str {
        "System journal"
    }

    fn description(&self) -> &'static str {
        "systemd journal logs (keeps the most recent 200 MiB)"
    }

    fn category(&self) -> crate::target::Category {
        crate::target::Category::Logs
    }

    fn tags(&self) -> &'static [&'static str] {
        &["systemd"]
    }

    fn privileged(&self, ctx: &Ctx) -> bool {
        ctx.distro.family != Family::Termux
    }

    fn scan(&self, _ctx: &Ctx) -> Result<Scan> {
        if !has("journalctl") {
            return Ok(Scan::default());
        }

        let mut bytes = 0;
        let mut details = Vec::new();
        for path in ["/var/log/journal", "/run/log/journal"] {
            let path = Path::new(path);
            if path.is_dir() {
                let size = dir_size(path);
                bytes += size;
                details.push(format!("{}: {}", path.display(), human(size)));
            }
        }

        let reclaimable = bytes.saturating_sub(KEEP);
        details.push(format!("reclaimable (keeps 200 MiB): {}", human(reclaimable)));
        Ok(Scan { bytes: reclaimable, details })
    }

    fn clean(&self, ctx: &Ctx, apply: bool) -> Result<Clean> {
        let before = self.scan(ctx)?.bytes;
        let vacuum_arg = match ctx.older_than {
            Some(duration) => format!("--vacuum-time={}s", duration.as_secs()),
            None => "--vacuum-size=200M".to_string(),
        };
        if !has("journalctl") {
            return Ok(Clean {
                freed:   0,
                actions: vec!["journalctl not available (systemd is not in use)".into()],
            });
        }
        if !apply {
            return Ok(Clean {
                freed:   before,
                actions: vec![
                    "would run: journalctl --rotate".into(),
                    format!("would run: journalctl {vacuum_arg}"),
                ],
            });
        }

        let Some(mut rotate) = privilege_command("journalctl") else {
            return Ok(Clean {
                freed:   0,
                actions: vec!["skipped: no sudo or doas available".into()],
            });
        };
        let Some(mut vacuum_cmd) = privilege_command("journalctl") else {
            return Ok(Clean {
                freed:   0,
                actions: vec!["skipped: no sudo or doas available".into()],
            });
        };

        let rotate_status = rotate.arg("--rotate").status()?;
        let vacuum_status = vacuum_cmd.arg(&vacuum_arg).status()?;
        let after = self.scan(ctx)?.bytes;
        Ok(Clean {
            freed:   before.saturating_sub(after),
            actions: vec![
                format!("ran: journalctl --rotate ({rotate_status})"),
                format!("ran: journalctl {vacuum_arg} ({vacuum_status})"),
            ],
        })
    }
}
