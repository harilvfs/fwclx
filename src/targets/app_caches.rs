use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;
use walkdir::WalkDir;

use crate::size::{dir_size, human};
use crate::target::{Clean, Ctx, Scan, Target};
use crate::targets::browser;

const CACHE_NAMES: &[&str] = &[
    "Cache",
    "Code Cache",
    "GPUCache",
    "DawnCache",
    "DawnGraphiteCache",
    "DawnWebGPUCache",
    "GrShaderCache",
    "ShaderCache",
    "CacheStorage",
    "ScriptCache",
    "blob_storage",
];

fn is_cache_dir_name(name: &str) -> bool {
    CACHE_NAMES.contains(&name)
}

fn is_real_dir(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir() && !meta.file_type().is_symlink())
}

fn collect_config(app: &Path, found: &mut BTreeSet<PathBuf>) {
    for entry in WalkDir::new(app)
        .max_depth(3)
        .follow_links(false)
        .into_iter()
        .filter_map(|entry| entry.ok())
    {
        if !entry.file_type().is_dir() {
            continue;
        }
        if is_cache_dir_name(&entry.file_name().to_string_lossy()) {
            found.insert(entry.path().to_path_buf());
        }
    }
}

fn data_skipped(name: &str) -> bool {
    matches!(
        name,
        "containers"
            | "flatpak"
            | "Steam"
            | "Trash"
            | "baloo"
            | "tracker"
            | "tracker3"
            | "systemd"
            | "gvfs-metadata"
    ) || name.starts_with("Trash-")
}

fn collect_data(app: &Path, found: &mut BTreeSet<PathBuf>) {
    let Some(name) = app.file_name().and_then(|name| name.to_str()) else {
        return;
    };
    if data_skipped(name) {
        return;
    }
    for name in ["cache", "Cache"] {
        let cache = app.join(name);
        if is_real_dir(&cache) {
            found.insert(cache);
        }
    }
}

fn candidate_dirs(ctx: &Ctx) -> Vec<PathBuf> {
    let tokens = browser::browser_tokens(ctx);
    let mut found = BTreeSet::new();

    if let Ok(entries) = fs::read_dir(&ctx.config) {
        for entry in entries.flatten() {
            if is_real_dir(&entry.path()) {
                collect_config(&entry.path(), &mut found);
            }
        }
    }
    if let Ok(entries) = fs::read_dir(&ctx.data) {
        for entry in entries.flatten() {
            if is_real_dir(&entry.path()) {
                collect_data(&entry.path(), &mut found);
            }
        }
    }

    let mut paths = Vec::new();
    for path in found {
        if !is_real_dir(&path) {
            continue;
        }
        if browser::is_browser_path(&ctx.home, &path, &tokens) {
            continue;
        }
        if paths.iter().any(|parent: &PathBuf| path.starts_with(parent)) {
            continue;
        }
        paths.push(path);
    }
    ctx.filter_paths(paths)
}

pub struct AppCaches;

impl Target for AppCaches {
    fn id(&self) -> &'static str {
        "app-caches"
    }

    fn name(&self) -> &'static str {
        "Desktop app caches (opt-in)"
    }

    fn description(&self) -> &'static str {
        "Electron and desktop app cache directories under ~/.config and ~/.local/share"
    }

    fn category(&self) -> crate::target::Category {
        crate::target::Category::Caches
    }

    fn tags(&self) -> &'static [&'static str] {
        &["desktop", "apps"]
    }

    fn safe_default(&self) -> bool {
        false
    }

    fn warning(&self) -> Option<&'static str> {
        Some("Opt-in. App caches regenerate on next launch; app data and settings stay untouched.")
    }

    fn scan(&self, ctx: &Ctx) -> Result<Scan> {
        let mut bytes = 0;
        let mut details = Vec::new();
        for path in candidate_dirs(ctx) {
            let size = dir_size(&path);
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

        for path in candidate_dirs(ctx) {
            let label = ctx.display_path(&path);
            if !apply {
                actions.push(format!("would remove {label}"));
                continue;
            }
            match fs::remove_dir_all(&path) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_electron_cache_directory_names() {
        assert!(is_cache_dir_name("Cache"));
        assert!(is_cache_dir_name("GPUCache"));
        assert!(is_cache_dir_name("Code Cache"));
        assert!(is_cache_dir_name("CacheStorage"));
        assert!(!is_cache_dir_name("User"));
        assert!(!is_cache_dir_name("Local Storage"));
    }
}
