use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::size::{dir_size, human};
use crate::target::{Clean, Ctx, Scan, Target};

pub struct ProjectCaches;

const CACHE_DIRS: &[&str] = &[
    "__pycache__",
    ".pytest_cache",
    ".mypy_cache",
    ".ruff_cache",
    ".pytype",
    ".hypothesis",
    ".tox",
    ".nox",
    ".next",
    ".nuxt",
    ".parcel-cache",
    ".turbo",
    ".nyc_output",
    "htmlcov",
];

const SKIP_DIRS: &[&str] =
    &[".git", "node_modules", "target", "dist", "vendor", "venv", ".venv", "site-packages"];

fn cache_file_name(name: &str) -> bool {
    matches!(name, ".coverage" | "coverage.xml" | "lcov.info")
}

fn is_coverage_dir(path: &Path) -> bool {
    const MARKERS: &[&str] = &["lcov-report", "coverage-final.json", "lcov.info", "clover.xml"];
    MARKERS.iter().any(|marker| path.join(marker).exists())
}

fn cache_dir_name(name: &str, path: &Path) -> bool {
    CACHE_DIRS.contains(&name) || (name == "coverage" && is_coverage_dir(path))
}

fn collect(root: &Path, depth: usize, found: &mut BTreeSet<PathBuf>) {
    if depth > 7 {
        return;
    }
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();

        if file_type.is_file() {
            if cache_file_name(&name) {
                found.insert(path);
            }
            continue;
        }
        if !file_type.is_dir() || file_type.is_symlink() {
            continue;
        }
        if cache_dir_name(&name, &path) {
            found.insert(path);
            continue;
        }
        if SKIP_DIRS.contains(&name.as_ref()) {
            continue;
        }
        if name.starts_with('.') && name != "." {
            continue;
        }
        collect(&path, depth + 1, found);
    }
}

fn candidates(ctx: &Ctx) -> Vec<PathBuf> {
    let mut found = BTreeSet::new();
    for root in &ctx.roots {
        if root.is_dir() {
            collect(root, 1, &mut found);
        }
    }
    let mut paths = Vec::new();
    for path in found {
        if paths.iter().any(|parent: &PathBuf| path.starts_with(parent)) {
            continue;
        }
        paths.push(path);
    }
    ctx.filter_paths(paths)
}

fn path_size(path: &Path) -> u64 {
    if path.is_dir() {
        dir_size(path)
    } else {
        fs::metadata(path).map(|meta| meta.len()).unwrap_or(0)
    }
}

impl Target for ProjectCaches {
    fn id(&self) -> &'static str {
        "test-caches"
    }

    fn name(&self) -> &'static str {
        "Project test caches (opt-in)"
    }

    fn description(&self) -> &'static str {
        "Python, JavaScript, and coverage caches inside project roots"
    }

    fn category(&self) -> crate::target::Category {
        crate::target::Category::Build
    }

    fn tags(&self) -> &'static [&'static str] {
        &["python", "javascript"]
    }

    fn safe_default(&self) -> bool {
        false
    }

    fn warning(&self) -> Option<&'static str> {
        Some(
            "Opt-in. Removes project-local test, lint, and coverage caches; source files stay untouched.",
        )
    }

    fn scan(&self, ctx: &Ctx) -> Result<Scan> {
        let mut bytes = 0;
        let mut entries: Vec<(u64, String)> = Vec::new();
        for path in candidates(ctx) {
            let size = path_size(&path);
            if size == 0 {
                continue;
            }
            bytes += size;
            entries.push((size, format!("{}: {}", ctx.display_path(&path), human(size))));
        }
        entries.sort_by_key(|entry| std::cmp::Reverse(entry.0));
        entries.truncate(20);
        Ok(Scan { bytes, details: entries.into_iter().map(|(_, line)| line).collect() })
    }

    fn clean(&self, ctx: &Ctx, apply: bool) -> Result<Clean> {
        let before = self.scan(ctx)?.bytes;
        let mut actions = Vec::new();

        for path in candidates(ctx) {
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
    fn recognizes_project_cache_names() {
        assert!(cache_dir_name("__pycache__", Path::new("/tmp/__pycache__")));
        assert!(cache_dir_name(".pytest_cache", Path::new("/tmp/.pytest_cache")));
        assert!(cache_dir_name(".next", Path::new("/tmp/.next")));
        assert!(cache_file_name(".coverage"));
        assert!(!cache_dir_name("dist", Path::new("/tmp/dist")));
        assert!(!cache_file_name("Cargo.toml"));
    }
}
