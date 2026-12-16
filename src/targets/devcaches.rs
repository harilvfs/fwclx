use anyhow::Result;

use crate::size::{dir_size, human};
use crate::target::{Clean, Ctx, Scan, Target, has};

// ladybird excluded on purpose
const DIRS: &[&str] = &[
    ".cache/tracker3",
    ".cache/nim",
    ".cache/libdnf5",
    ".cache/nix",
    ".cache/wine",
    ".cache/sccache",
    ".codex/.tmp",
];

pub struct DevCaches;

impl Target for DevCaches {
    fn id(&self) -> &'static str {
        "dev-caches"
    }

    fn name(&self) -> &'static str {
        "App / dev caches"
    }

    fn description(&self) -> &'static str {
        "tracker, nim, libdnf5, nix, wine, sccache, codex tmp, pnpm store (Ladybird and Brave excluded)"
    }

    fn scan(&self, ctx: &Ctx) -> Result<Scan> {
        let mut bytes = 0;
        let mut details = Vec::new();

        for relative in DIRS {
            let path = ctx.home.join(relative);
            if path.exists() {
                let size = dir_size(&path);
                bytes += size;
                details.push(format!("{relative}: {}", human(size)));
            }
        }

        let pnpm = ctx.home.join(".local/share/pnpm/store");
        if pnpm.exists() {
            let size = dir_size(&pnpm);
            bytes += size;
            details.push(format!(".local/share/pnpm/store: {}", human(size)));
        }

        Ok(Scan { bytes, details })
    }

    fn clean(&self, ctx: &Ctx, apply: bool) -> Result<Clean> {
        let before = self.scan(ctx)?.bytes;
        let mut actions = Vec::new();

        for relative in DIRS {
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

        let pnpm = ctx.home.join(".local/share/pnpm/store");
        if pnpm.exists() {
            if apply {
                if has("pnpm") {
                    let _ = std::process::Command::new("pnpm").args(["store", "prune"]).status();
                    actions.push("ran: pnpm store prune".into());
                } else if std::fs::remove_dir_all(&pnpm).is_ok() {
                    actions.push("removed .local/share/pnpm/store".into());
                }
            } else {
                actions.push("would prune .local/share/pnpm/store".into());
            }
        }

        let freed = if apply { before.saturating_sub(self.scan(ctx)?.bytes) } else { before };
        Ok(Clean { freed, actions })
    }
}
