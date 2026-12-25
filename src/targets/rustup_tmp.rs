use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::size::{dir_size, human};
use crate::target::{Clean, Ctx, Scan, Target};

fn roots(ctx: &Ctx) -> [PathBuf; 2] {
    [ctx.rustup.join("tmp"), ctx.rustup.join("downloads")]
}

fn entries(ctx: &Ctx) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for root in roots(ctx) {
        if !root.is_dir() {
            continue;
        }
        let Ok(read) = std::fs::read_dir(&root) else {
            continue;
        };
        for entry in read.flatten() {
            found.push(entry.path());
        }
    }
    found.sort();
    ctx.filter_paths(found)
}

fn path_size(path: &Path) -> u64 {
    if path.is_dir() {
        dir_size(path)
    } else {
        std::fs::metadata(path).map(|meta| meta.len()).unwrap_or(0)
    }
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

    fn category(&self) -> crate::target::Category {
        crate::target::Category::Caches
    }

    fn tags(&self) -> &'static [&'static str] {
        &["rust"]
    }

    fn scan(&self, ctx: &Ctx) -> Result<Scan> {
        let mut bytes = 0;
        let mut details = Vec::new();
        for path in entries(ctx) {
            let size = path_size(&path);
            if size > 0 {
                bytes += size;
                details.push(format!("{}: {}", ctx.display_path(&path), human(size)));
            }
        }
        Ok(Scan { bytes, details })
    }

    fn clean(&self, ctx: &Ctx, apply: bool) -> Result<Clean> {
        let before = self.scan(ctx)?.bytes;
        let mut actions = Vec::new();

        for path in entries(ctx) {
            let label = ctx.display_path(&path);
            if !apply {
                actions.push(format!("would remove {label}"));
                continue;
            }
            let result = if path.is_dir() {
                std::fs::remove_dir_all(&path)
            } else {
                std::fs::remove_file(&path)
            };
            match result {
                Ok(()) => actions.push(format!("removed {label}")),
                Err(error) => actions.push(format!("failed to remove {label}: {error}")),
            }
        }

        if actions.is_empty() {
            actions.push("nothing to remove".into());
        }

        let freed = if apply { before.saturating_sub(self.scan(ctx)?.bytes) } else { before };
        Ok(Clean { freed, actions })
    }
}
