use std::path::{Path, PathBuf};

use anyhow::Result;
use walkdir::WalkDir;

use crate::size::{dir_size, human};
use crate::target::{Clean, Ctx, Scan, Target};

pub struct Builds;

fn artifact_dirs(root: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = Vec::new();
    // never delete the build output the running binary lives in
    let current_exe = std::env::current_exe().ok();

    for entry in WalkDir::new(root)
        .max_depth(7)
        .follow_links(false)
        .into_iter()
        .filter_map(|entry| entry.ok())
    {
        if !entry.file_type().is_dir() {
            continue;
        }
        if found.iter().any(|dir| entry.path().starts_with(dir)) {
            continue;
        }

        let name = entry.file_name().to_string_lossy();
        let parent = entry.path().parent().unwrap_or(Path::new(""));
        let is_target = name == "target" && parent.join("Cargo.toml").exists();
        let is_node_modules = name == "node_modules" && parent.join("package.json").exists();

        if is_target || is_node_modules {
            if is_target
                && let Some(exe) = &current_exe
                && exe.starts_with(entry.path())
            {
                continue;
            }
            found.push(entry.path().to_path_buf());
        }
    }

    found
}

impl Target for Builds {
    fn id(&self) -> &'static str {
        "builds"
    }

    fn name(&self) -> &'static str {
        "Project build artifacts"
    }

    fn description(&self) -> &'static str {
        "Rust target/ and JS node_modules/ directories (regenerable)"
    }

    fn scan(&self, ctx: &Ctx) -> Result<Scan> {
        let mut total = 0;
        let mut entries: Vec<(u64, String)> = Vec::new();

        for root in &ctx.roots {
            if !root.exists() {
                continue;
            }
            for dir in artifact_dirs(root) {
                let size = dir_size(&dir);
                if size == 0 {
                    continue;
                }
                total += size;
                entries.push((size, format!("{}: {}", dir.display(), human(size))));
            }
        }

        entries.sort_by_key(|entry| std::cmp::Reverse(entry.0));
        entries.truncate(20);
        let details = entries.into_iter().map(|(_, line)| line).collect();

        Ok(Scan { bytes: total, details })
    }

    fn clean(&self, ctx: &Ctx, apply: bool) -> Result<Clean> {
        let before = self.scan(ctx)?.bytes;
        let mut actions = Vec::new();

        for root in &ctx.roots {
            if !root.exists() {
                continue;
            }
            for dir in artifact_dirs(root) {
                if apply {
                    if std::fs::remove_dir_all(&dir).is_ok() {
                        actions.push(format!("removed {}", dir.display()));
                    }
                } else {
                    actions.push(format!("would remove {}", dir.display()));
                }
            }
        }

        let freed = if apply { before.saturating_sub(self.scan(ctx)?.bytes) } else { before };
        Ok(Clean { freed, actions })
    }
}
