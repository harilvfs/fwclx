use std::fs;
use std::path::{Component, Path, PathBuf};

use anyhow::Result;
use walkdir::WalkDir;

use crate::size::human;
use crate::target::{Clean, Ctx, Scan, Target};
use crate::targets::logs::rotated_name;

pub struct UserLogs;

fn is_crash_path(relative: &Path, name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".crash") || lower.ends_with(".dmp") || lower.ends_with(".core") {
        return true;
    }
    relative.components().any(|component| match component {
        Component::Normal(value) => matches!(
            value.to_string_lossy().to_ascii_lowercase().as_str(),
            "crash" | "crashes" | "coredump" | "coredumps"
        ),
        _ => false,
    })
}

fn files_in(ctx: &Ctx, crash: bool) -> Vec<PathBuf> {
    if !ctx.state.is_dir() {
        return Vec::new();
    }
    let mut files = Vec::new();
    for entry in WalkDir::new(&ctx.state).max_depth(6).follow_links(false).into_iter().flatten() {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let Ok(relative) = path.strip_prefix(&ctx.state) else {
            continue;
        };
        let name = entry.file_name().to_string_lossy();
        let matched = if crash { is_crash_path(relative, &name) } else { rotated_name(&name) };
        if matched {
            files.push(path.to_path_buf());
        }
    }
    ctx.filter_paths(files)
}

fn total(paths: &[PathBuf]) -> u64 {
    paths.iter().filter_map(|path| fs::metadata(path).ok()).map(|meta| meta.len()).sum()
}

impl Target for UserLogs {
    fn id(&self) -> &'static str {
        "user-logs"
    }

    fn name(&self) -> &'static str {
        "User state logs"
    }

    fn description(&self) -> &'static str {
        "Rotated logs and crash files under XDG_STATE_HOME"
    }

    fn category(&self) -> crate::target::Category {
        crate::target::Category::Logs
    }

    fn tags(&self) -> &'static [&'static str] {
        &["logs", "crash"]
    }

    fn scan(&self, ctx: &Ctx) -> Result<Scan> {
        let rotated = files_in(ctx, false);
        let crashes: Vec<PathBuf> =
            files_in(ctx, true).into_iter().filter(|path| !rotated.contains(path)).collect();
        let log_bytes = total(&rotated);
        let crash_bytes = total(&crashes);
        let mut details = Vec::new();

        if log_bytes > 0 {
            details.push(format!("{} rotated log file(s): {}", rotated.len(), human(log_bytes)));
        }
        if crash_bytes > 0 {
            details.push(format!("{} crash file(s): {}", crashes.len(), human(crash_bytes)));
        }

        Ok(Scan { bytes: log_bytes + crash_bytes, details })
    }

    fn clean(&self, ctx: &Ctx, apply: bool) -> Result<Clean> {
        let mut files = files_in(ctx, false);
        files.extend(files_in(ctx, true));
        files.sort();
        files.dedup();
        let bytes = total(&files);

        if files.is_empty() {
            return Ok(Clean { freed: 0, actions: vec!["nothing to remove".into()] });
        }

        if !apply {
            return Ok(Clean {
                freed:   bytes,
                actions: vec![format!(
                    "would delete {} rotated log or crash file(s) under {}",
                    files.len(),
                    ctx.display_path(&ctx.state)
                )],
            });
        }

        let mut actions = Vec::new();
        let mut deleted = 0usize;
        for path in files {
            match fs::remove_file(&path) {
                Ok(()) => deleted += 1,
                Err(error) => {
                    actions.push(format!("failed to remove {}: {error}", ctx.display_path(&path)))
                }
            }
        }
        if deleted > 0 {
            actions.insert(0, format!("deleted {deleted} rotated log or crash file(s)"));
        }
        if actions.is_empty() {
            actions.push("nothing to remove".into());
        }

        let freed = bytes.saturating_sub(self.scan(ctx)?.bytes);
        Ok(Clean { freed, actions })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_user_crash_paths() {
        assert!(is_crash_path(Path::new("app/crash/report.txt"), "report.txt"));
        assert!(is_crash_path(Path::new("app/report.crash"), "report.crash"));
        assert!(!is_crash_path(Path::new("app/cache.txt"), "cache.txt"));
    }
}
