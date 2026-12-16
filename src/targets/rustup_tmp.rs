use std::path::PathBuf;

use anyhow::Result;

use crate::size::{dir_size, human};
use crate::target::{Clean, Ctx, Scan, Target};

fn paths(ctx: &Ctx) -> [PathBuf; 2] {
    [ctx.rustup.join("tmp"), ctx.rustup.join("downloads")]
}

pub struct RustupTmp;

impl Target for RustupTmp {
    fn id(&self) -> &'static str {
        "rustup-tmp"
    }

    fn name(&self) -> &'static str {
        "rustup temp/downloads"
    }

    fn description(&self) -> &'static str {
        "Leftover rustup temporary and partial download files"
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
                actions.push(format!("would clear {label}"));
                continue;
            }
            let result = std::fs::read_dir(&path).map(|entries| {
                for entry in entries.flatten() {
                    let child = entry.path();
                    if child.is_dir() {
                        let _ = std::fs::remove_dir_all(&child);
                    } else {
                        let _ = std::fs::remove_file(&child);
                    }
                }
            });
            match result {
                Ok(()) => actions.push(format!("cleared {label}")),
                Err(error) => actions.push(format!("failed to clear {label}: {error}")),
            }
        }

        let freed = if apply { before.saturating_sub(self.scan(ctx)?.bytes) } else { before };
        Ok(Clean { freed, actions })
    }
}
