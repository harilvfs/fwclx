use anyhow::Result;

use crate::size::{dir_size, human};
use crate::target::{Clean, Ctx, Scan, Target};

const PATHS: &[&str] = &[".cargo/registry/cache", ".cargo/registry/src"];

pub struct CargoCache;

impl Target for CargoCache {
    fn id(&self) -> &'static str {
        "cargo"
    }

    fn name(&self) -> &'static str {
        "Cargo registry cache"
    }

    fn description(&self) -> &'static str {
        "Downloaded crate sources/cache (re-fetched on the next build)"
    }

    fn scan(&self, ctx: &Ctx) -> Result<Scan> {
        let mut bytes = 0;
        let mut details = Vec::new();
        for relative in PATHS {
            let path = ctx.home.join(relative);
            if path.exists() {
                let size = dir_size(&path);
                bytes += size;
                details.push(format!("{relative}: {}", human(size)));
            }
        }
        Ok(Scan { bytes, details })
    }

    fn clean(&self, ctx: &Ctx, apply: bool) -> Result<Clean> {
        let before = self.scan(ctx)?.bytes;
        let mut actions = Vec::new();

        for relative in PATHS {
            let path = ctx.home.join(relative);
            if !path.exists() {
                continue;
            }
            if apply {
                if std::fs::remove_dir_all(&path).is_ok() {
                    actions.push(format!("removed {relative}"));
                }
            } else {
                actions.push(format!("would remove {relative}"));
            }
        }

        let freed = if apply { before.saturating_sub(self.scan(ctx)?.bytes) } else { before };
        Ok(Clean { freed, actions })
    }
}
