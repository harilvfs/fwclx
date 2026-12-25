use std::path::PathBuf;

use anyhow::Result;

use crate::size::{dir_size, human};
use crate::target::{Clean, Ctx, Scan, Target};

fn paths(ctx: &Ctx) -> Vec<PathBuf> {
    ctx.filter_paths(vec![ctx.cargo.join("registry/cache"), ctx.cargo.join("registry/src")])
}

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

    fn category(&self) -> crate::target::Category {
        crate::target::Category::Caches
    }

    fn tags(&self) -> &'static [&'static str] {
        &["rust"]
    }

    fn scan(&self, ctx: &Ctx) -> Result<Scan> {
        let mut bytes = 0;
        let mut details = Vec::new();
        for path in paths(ctx) {
            if path.is_dir() {
                let size = dir_size(&path);
                bytes += size;
                details.push(format!("{}: {}", ctx.display_path(&path), human(size)));
            }
        }
        Ok(Scan { bytes, details })
    }

    fn clean(&self, ctx: &Ctx, apply: bool) -> Result<Clean> {
        let before = self.scan(ctx)?.bytes;
        let mut actions = Vec::new();

        for path in paths(ctx) {
            if !path.is_dir() {
                continue;
            }
            let label = ctx.display_path(&path);
            if !apply {
                actions.push(format!("would remove {label}"));
                continue;
            }
            match std::fs::remove_dir_all(&path) {
                Ok(()) => actions.push(format!("removed {label}")),
                Err(error) => actions.push(format!("failed to remove {label}: {error}")),
            }
        }

        let freed = if apply { before.saturating_sub(self.scan(ctx)?.bytes) } else { before };
        Ok(Clean { freed, actions })
    }
}
