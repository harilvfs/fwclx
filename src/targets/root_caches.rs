use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::distro::Family;
use crate::size::human;
use crate::target::{Clean, Ctx, Scan, Target, privilege_command};

fn root_home() -> PathBuf {
    if let Ok(content) = std::fs::read_to_string("/etc/passwd") {
        for line in content.lines() {
            let mut fields = line.split(':');
            if fields.next() != Some("root") {
                continue;
            }
            let home = fields.nth(4);
            if let Some(home) = home
                .filter(|home| !home.is_empty())
                .map(PathBuf::from)
                .filter(|home| home.is_absolute() && home != Path::new("/"))
            {
                return home;
            }
        }
    }
    PathBuf::from("/root")
}

fn paths() -> [PathBuf; 1] {
    [root_home().join(".cache")]
}

fn size(path: &Path) -> u64 {
    let Some(mut command) = privilege_command("du") else {
        return 0;
    };
    let output = match command.arg("-sk").arg(path).output() {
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
        "Root user's XDG cache directory (requires root)"
    }

    fn category(&self) -> crate::target::Category {
        crate::target::Category::Caches
    }

    fn tags(&self) -> &'static [&'static str] {
        &["root"]
    }

    fn privileged(&self, ctx: &Ctx) -> bool {
        ctx.distro.family != Family::Termux
    }

    fn scan(&self, ctx: &Ctx) -> Result<Scan> {
        let mut bytes = 0;
        let mut details = Vec::new();
        for path in ctx.filter_paths(paths().to_vec()) {
            if path.exists() {
                let size = size(&path);
                if size > 0 {
                    details.push(format!("{}: {}", path.display(), human(size)));
                    bytes += size;
                }
            }
        }
        Ok(Scan { bytes, details })
    }

    fn clean(&self, ctx: &Ctx, apply: bool) -> Result<Clean> {
        let before = self.scan(ctx)?.bytes;
        let existing: Vec<PathBuf> = ctx
            .filter_paths(paths().into_iter().filter(|path| path.exists()).collect())
            .into_iter()
            .collect();

        if existing.is_empty() {
            return Ok(Clean { freed: 0, actions: vec!["nothing to remove".into()] });
        }

        if !apply {
            return Ok(Clean {
                freed:   before,
                actions: existing
                    .iter()
                    .map(|path| format!("would remove {}", path.display()))
                    .collect(),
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
