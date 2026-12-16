use anyhow::Result;

use crate::size::{dir_size, human};
use crate::target::{Clean, Ctx, Scan, Target};

const RELATIVE: &[&str] = &[
    ".cache/yay",
    ".cache/git-cliff-core",
    ".cache/ms-playwright",
    ".cache/rod",
    ".cache/pip",
    ".cache/node-gyp",
    ".cache/uv",
    ".cache/npm",
    ".cache/pnpm",
    ".cache/go-build",
    ".cache/thumbnails",
    ".cache/mesa_shader_cache",
    ".npm/_cacache",
    ".bun/install/cache",
    ".gradle/caches",
];

pub struct Caches;

impl Target for Caches {
    fn id(&self) -> &'static str {
        "caches"
    }

    fn name(&self) -> &'static str {
        "User & dev caches"
    }

    fn description(&self) -> &'static str {
        "Regenerable caches (yay, npm, bun, gradle, pip, playwright, ...)"
    }

    fn scan(&self, ctx: &Ctx) -> Result<Scan> {
        let mut bytes = 0;
        let mut details = Vec::new();
        for relative in RELATIVE {
            let path = ctx.home.join(relative);
            if path.exists() {
                let size = dir_size(&path);
                if size > 0 {
                    details.push(format!("{relative}: {}", human(size)));
                }
                bytes += size;
            }
        }
        Ok(Scan { bytes, details })
    }

    fn clean(&self, ctx: &Ctx, apply: bool) -> Result<Clean> {
        let before = self.scan(ctx)?.bytes;
        let mut actions = Vec::new();

        for relative in RELATIVE {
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
