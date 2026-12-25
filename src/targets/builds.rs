use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::size::{dir_size, human};
use crate::target::{Clean, Ctx, Scan, Target};

pub struct Builds;

fn is_running_output(exe: Option<&Path>, exe_canon: Option<&Path>, path: &Path) -> bool {
    exe.is_some_and(|exe| exe.starts_with(path))
        || exe_canon.is_some_and(|exe| exe.starts_with(path))
}

fn collect(
    root: &Path,
    depth: usize,
    exe: Option<&Path>,
    exe_canon: Option<&Path>,
    found: &mut BTreeSet<PathBuf>,
) {
    if depth > 7 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };

    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if !file_type.is_dir() {
            continue;
        }

        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') {
            continue;
        }

        let path = entry.path();
        let is_target = name == "target" && root.join("Cargo.toml").is_file();
        let is_node_modules = name == "node_modules" && root.join("package.json").is_file();

        if is_target || is_node_modules {
            if is_target && is_running_output(exe, exe_canon, &path) {
                continue;
            }
            found.insert(path);
            continue;
        }

        if name == "node_modules" {
            continue;
        }
        collect(&path, depth + 1, exe, exe_canon, found);
    }
}

fn artifact_dirs(ctx: &Ctx) -> Vec<PathBuf> {
    // never delete the build output the running binary lives in
    let exe = std::env::current_exe().ok();
    let exe_canon = exe.as_deref().and_then(|path| path.canonicalize().ok());
    let mut found = BTreeSet::new();

    for root in &ctx.roots {
        if root.is_dir() {
            collect(root, 1, exe.as_deref(), exe_canon.as_deref(), &mut found);
        }
    }

    ctx.filter_paths(found.into_iter().collect())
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

    fn category(&self) -> crate::target::Category {
        crate::target::Category::Build
    }

    fn tags(&self) -> &'static [&'static str] {
        &["rust", "javascript"]
    }

    fn scan(&self, ctx: &Ctx) -> Result<Scan> {
        let mut total = 0;
        let mut entries: Vec<(u64, String)> = Vec::new();

        for dir in artifact_dirs(ctx) {
            let size = dir_size(&dir);
            if size == 0 {
                continue;
            }
            total += size;
            entries.push((size, format!("{}: {}", ctx.display_path(&dir), human(size))));
        }

        entries.sort_by_key(|entry| std::cmp::Reverse(entry.0));
        entries.truncate(20);
        let details = entries.into_iter().map(|(_, line)| line).collect();

        Ok(Scan { bytes: total, details })
    }

    fn clean(&self, ctx: &Ctx, apply: bool) -> Result<Clean> {
        let before = self.scan(ctx)?.bytes;
        let mut actions = Vec::new();

        for dir in artifact_dirs(ctx) {
            let label = ctx.display_path(&dir);
            if !apply {
                actions.push(format!("would remove {label}"));
                continue;
            }
            match std::fs::remove_dir_all(&dir) {
                Ok(()) => actions.push(format!("removed {label}")),
                Err(error) => actions.push(format!("failed to remove {label}: {error}")),
            }
        }

        let freed = if apply { before.saturating_sub(self.scan(ctx)?.bytes) } else { before };
        Ok(Clean { freed, actions })
    }
}
