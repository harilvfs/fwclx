use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::size::{dir_size, human};
use crate::target::{Clean, Ctx, Scan, Target};
use crate::targets::browser;

fn env_cache_var(key: &str) -> bool {
    let key = key.to_ascii_uppercase();
    key == "XDG_CACHE_HOME"
        || key.ends_with("CACHE")
        || key.ends_with("CACHE_DIR")
        || key.ends_with("CACHE_HOME")
        || key.ends_with("CACHE_FOLDER")
        || key.ends_with("CACHE_PATH")
}

fn cache_dir_name(name: &str) -> bool {
    matches!(name.to_ascii_lowercase().as_str(), "cache" | "caches" | "_cacache" | ".cache")
}

fn is_under(path: &Path, base: &Path) -> bool {
    if path.starts_with(base) {
        return true;
    }
    match (fs::canonicalize(path), fs::canonicalize(base)) {
        (Ok(path), Ok(base)) => path.starts_with(base),
        _ => false,
    }
}

fn excluded(ctx: &Ctx, path: &Path) -> bool {
    is_under(path, &ctx.cache) || is_under(path, &ctx.cargo) || is_under(path, &ctx.rustup)
}

fn safe_env_dir(ctx: &Ctx, path: &Path) -> bool {
    if !path.is_absolute() {
        return false;
    }
    let Ok(metadata) = fs::symlink_metadata(path) else {
        return false;
    };
    if !metadata.is_dir() {
        return false;
    }
    let (Ok(home), Ok(canonical)) = (fs::canonicalize(&ctx.home), fs::canonicalize(path)) else {
        return false;
    };
    canonical != home && canonical.starts_with(&home) && !excluded(ctx, path)
}

fn env_paths(ctx: &Ctx) -> Vec<PathBuf> {
    let mut paths = BTreeSet::new();
    for (key, value) in std::env::vars_os() {
        if !env_cache_var(&key.to_string_lossy()) {
            continue;
        }
        let path = PathBuf::from(value);
        if safe_env_dir(ctx, &path) {
            paths.insert(path);
        }
    }
    paths.into_iter().collect()
}

fn collect_child_caches(dir: &Path, depth: usize, found: &mut BTreeSet<PathBuf>) {
    if depth >= 3 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if !file_type.is_dir() || file_type.is_symlink() {
            continue;
        }
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let path = entry.path();
        if cache_dir_name(&name) {
            found.insert(path);
            continue;
        }
        if name.starts_with('.') {
            continue;
        }
        collect_child_caches(&path, depth + 1, found);
    }
}

fn hidden_paths(ctx: &Ctx, tokens: &BTreeSet<String>) -> Vec<PathBuf> {
    let mut found = BTreeSet::new();
    let Ok(entries) = fs::read_dir(&ctx.home) else {
        return Vec::new();
    };

    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if !file_type.is_dir() || file_type.is_symlink() {
            continue;
        }
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.starts_with('.')
            || matches!(name.as_ref(), ".cache" | ".config" | ".local" | ".var")
        {
            continue;
        }
        let path = entry.path();
        if excluded(ctx, &path) || browser::is_browser_path(&ctx.home, &path, tokens) {
            continue;
        }
        if name.to_ascii_lowercase().contains("cache") {
            found.insert(path);
            continue;
        }
        collect_child_caches(&path, 0, &mut found);
    }

    found.into_iter().collect()
}

fn paths(ctx: &Ctx) -> Vec<PathBuf> {
    let tokens = browser::browser_tokens(ctx);
    let mut found: BTreeSet<PathBuf> = env_paths(ctx).into_iter().collect();
    found.extend(hidden_paths(ctx, &tokens));

    let mut paths = Vec::new();
    for path in found {
        if excluded(ctx, &path) || browser::is_browser_path(&ctx.home, &path, &tokens) {
            continue;
        }
        if paths.iter().any(|parent: &PathBuf| path.starts_with(parent)) {
            continue;
        }
        paths.push(path);
    }
    ctx.filter_paths(paths)
}

pub struct DevCaches;

impl Target for DevCaches {
    fn id(&self) -> &'static str {
        "dev-caches"
    }

    fn name(&self) -> &'static str {
        "External dev caches"
    }

    fn description(&self) -> &'static str {
        "Caches outside XDG_CACHE_HOME declared by cache variables or hidden tool directories"
    }

    fn category(&self) -> crate::target::Category {
        crate::target::Category::Caches
    }

    fn tags(&self) -> &'static [&'static str] {
        &["development"]
    }

    fn scan(&self, ctx: &Ctx) -> Result<Scan> {
        let mut bytes = 0;
        let mut details = Vec::new();

        for path in paths(ctx) {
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

        for path in paths(ctx) {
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

        let freed = if apply { before.saturating_sub(self.scan(ctx)?.bytes) } else { before };
        Ok(Clean { freed, actions })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_cache_environment_variables() {
        assert!(env_cache_var("XDG_CACHE_HOME"));
        assert!(env_cache_var("PIP_CACHE_DIR"));
        assert!(env_cache_var("NPM_CONFIG_CACHE"));
        assert!(env_cache_var("GOCACHE"));
        assert!(!env_cache_var("PATH"));
        assert!(!env_cache_var("CARGO_HOME"));
    }

    #[test]
    fn recognizes_generic_cache_directory_names() {
        assert!(cache_dir_name("cache"));
        assert!(cache_dir_name("Caches"));
        assert!(cache_dir_name("_cacache"));
        assert!(!cache_dir_name("cache2"));
        assert!(!cache_dir_name("source"));
    }
}
