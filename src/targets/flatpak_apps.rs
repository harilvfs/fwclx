use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::size::{dir_size, human};
use crate::target::{Clean, Ctx, Scan, Target};

pub struct FlatpakApps;

fn cache_dirs(ctx: &Ctx) -> Vec<PathBuf> {
    let base = ctx.home.join(".var/app");
    let Ok(entries) = fs::read_dir(&base) else {
        return Vec::new();
    };
    let mut dirs = Vec::new();
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if !file_type.is_dir() || file_type.is_symlink() {
            continue;
        }
        let cache = entry.path().join("cache");
        let Ok(meta) = fs::symlink_metadata(&cache) else {
            continue;
        };
        if meta.is_dir() && !meta.file_type().is_symlink() {
            dirs.push(cache);
        }
    }
    dirs.sort();
    ctx.filter_paths(dirs)
}

fn label(ctx: &Ctx, path: &Path) -> String {
    path.strip_prefix(ctx.home.join(".var/app"))
        .map(|relative| relative.display().to_string())
        .unwrap_or_else(|_| ctx.display_path(path))
}

impl Target for FlatpakApps {
    fn id(&self) -> &'static str {
        "flatpak-apps"
    }

    fn name(&self) -> &'static str {
        "Flatpak app caches (opt-in)"
    }

    fn description(&self) -> &'static str {
        "Cache directories for Flatpak apps; app data and config stay untouched"
    }

    fn category(&self) -> crate::target::Category {
        crate::target::Category::Caches
    }

    fn tags(&self) -> &'static [&'static str] {
        &["flatpak"]
    }

    fn safe_default(&self) -> bool {
        false
    }

    fn warning(&self) -> Option<&'static str> {
        Some(
            "Opt-in. Removes only per-app cache directories under ~/.var/app; app data, config, and saves stay untouched.",
        )
    }

    fn scan(&self, ctx: &Ctx) -> Result<Scan> {
        let mut bytes = 0;
        let mut details = Vec::new();
        for dir in cache_dirs(ctx) {
            let size = dir_size(&dir);
            if size > 0 {
                bytes += size;
                details.push(format!("{}: {}", label(ctx, &dir), human(size)));
            }
        }
        Ok(Scan { bytes, details })
    }

    fn clean(&self, ctx: &Ctx, apply: bool) -> Result<Clean> {
        let before = self.scan(ctx)?.bytes;
        let mut actions = Vec::new();

        for dir in cache_dirs(ctx) {
            let name = label(ctx, &dir);
            if !apply {
                actions.push(format!("would remove {name}"));
                continue;
            }
            match fs::remove_dir_all(&dir) {
                Ok(()) => actions.push(format!("removed {name}")),
                Err(error) => actions.push(format!("failed to remove {name}: {error}")),
            }
        }

        if actions.is_empty() {
            actions.push("nothing to remove".into());
        }

        let freed = if apply { before.saturating_sub(self.scan(ctx)?.bytes) } else { before };
        Ok(Clean { freed, actions })
    }
}
