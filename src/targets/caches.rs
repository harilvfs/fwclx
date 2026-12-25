use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::size::{dir_size, human};
use crate::target::{Clean, Ctx, Scan, Target};
use crate::targets::browser;

fn overlaps_browser_cache(path: &Path, browser_caches: &[PathBuf]) -> bool {
    browser_caches.iter().any(|cache| cache == path || cache.starts_with(path))
}

fn entries(ctx: &Ctx) -> Vec<PathBuf> {
    let browser_caches = browser::cache_paths(ctx);
    let mut paths = Vec::new();
    if let Ok(read) = fs::read_dir(&ctx.cache) {
        for entry in read.flatten() {
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_symlink() || !(file_type.is_dir() || file_type.is_file()) {
                continue;
            }
            let path = entry.path();
            if overlaps_browser_cache(&path, &browser_caches) {
                continue;
            }
            paths.push(path);
        }
    }

    let legacy_thumbnails = ctx.home.join(".thumbnails");
    let legacy_is_dir = fs::symlink_metadata(&legacy_thumbnails)
        .is_ok_and(|meta| meta.is_dir() && !meta.file_type().is_symlink());
    if legacy_is_dir && !overlaps_browser_cache(&legacy_thumbnails, &browser_caches) {
        paths.push(legacy_thumbnails);
    }
    paths.sort();
    ctx.filter_paths(paths)
}

fn path_size(path: &Path) -> u64 {
    if path.is_dir() {
        dir_size(path)
    } else {
        fs::metadata(path).map(|meta| meta.len()).unwrap_or(0)
    }
}

pub struct Caches;

impl Target for Caches {
    fn id(&self) -> &'static str {
        "caches"
    }

    fn name(&self) -> &'static str {
        "User caches"
    }

    fn description(&self) -> &'static str {
        "User cache entries under XDG_CACHE_HOME and legacy ~/.thumbnails (browser caches use the opt-in browser target)"
    }

    fn category(&self) -> crate::target::Category {
        crate::target::Category::Caches
    }

    fn tags(&self) -> &'static [&'static str] {
        &["xdg"]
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
            let result =
                if path.is_dir() { fs::remove_dir_all(&path) } else { fs::remove_file(&path) };
            match result {
                Ok(()) => actions.push(format!("removed {label}")),
                Err(error) => actions.push(format!("failed to remove {label}: {error}")),
            }
        }

        let freed = if apply { before.saturating_sub(self.scan(ctx)?.bytes) } else { before };
        Ok(Clean { freed, actions })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_entries_that_contain_browser_caches() {
        let root = Path::new("/home/user/.cache");
        let browser_caches = vec![root.join("example/cache"), root.join("example-browser")];
        assert!(overlaps_browser_cache(&root.join("example"), &browser_caches));
        assert!(overlaps_browser_cache(&root.join("example/cache"), &browser_caches));
        assert!(overlaps_browser_cache(&root.join("example-browser"), &browser_caches));
        assert!(!overlaps_browser_cache(&root.join("other"), &browser_caches));
    }
}
