use std::path::Path;

use anyhow::Result;

use crate::distro::Family;
use crate::size::human;
use crate::target::{Clean, Ctx, Scan, Target, privilege_command};

const PATHS: &[&str] = &["/root/.cargo/registry", "/root/.npm/_cacache", "/root/.cache"];

fn size(path: &str) -> u64 {
    let Some(mut command) = privilege_command("du") else {
        return 0;
    };
    let output = match command.args(["-sk", path]).output() {
        Ok(output) if output.status.success() => output,
        _ => return 0,
    };
    String::from_utf8_lossy(&output.stdout)
        .split_whitespace()
        .next()
        .and_then(|value| value.parse::<u64>().ok())
        .map(|kib| kib.saturating_mul(1024))
        .unwrap_or(0)
}

pub struct RootCaches;

impl Target for RootCaches {
    fn id(&self) -> &'static str {
        "root-caches"
    }

    fn name(&self) -> &'static str {
        "Root caches"
    }

    fn description(&self) -> &'static str {
        "Caches under /root (requires root)"
    }

    fn privileged(&self, ctx: &Ctx) -> bool {
        ctx.distro.family != Family::Termux
    }

    fn scan(&self, _ctx: &Ctx) -> Result<Scan> {
        let mut bytes = 0;
        let mut details = Vec::new();
        for path in PATHS {
            if Path::new(path).exists() {
                let size = size(path);
                if size > 0 {
                    details.push(format!("{path}: {}", human(size)));
                    bytes += size;
                }
            }
        }
        Ok(Scan { bytes, details })
    }

    fn clean(&self, ctx: &Ctx, apply: bool) -> Result<Clean> {
        let before = self.scan(ctx)?.bytes;
        let existing: Vec<&str> =
            PATHS.iter().copied().filter(|path| Path::new(path).exists()).collect();

        if existing.is_empty() {
            return Ok(Clean { freed: 0, actions: vec!["nothing to remove".into()] });
        }

        if !apply {
            return Ok(Clean {
                freed:   before,
                actions: existing.iter().map(|path| format!("would remove {path}")).collect(),
            });
        }

        let Some(mut command) = privilege_command("rm") else {
            return Ok(Clean {
                freed:   0,
                actions: vec!["skipped: no sudo or doas available".into()],
            });
        };
        command.arg("-rf").args(&existing);
        let status = command.status()?;
        let after = self.scan(ctx)?.bytes;
        Ok(Clean {
            freed:   before.saturating_sub(after),
            actions: vec![format!("removed root caches ({status})")],
        })
    }
}
