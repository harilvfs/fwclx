use std::fs;
use std::path::PathBuf;

use anyhow::Result;
use walkdir::WalkDir;

use crate::size::human;
use crate::target::{Clean, Ctx, Scan, Target};
use crate::targets::logs::rotated_name;

fn is_crash_file(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".crash") || lower.ends_with(".dmp") || lower.ends_with(".core")
}

fn candidates(ctx: &Ctx) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    let xsession_old = ctx.home.join(".xsession-errors.old");
    if xsession_old.is_file() {
        paths.push(xsession_old);
    }

    for root in [ctx.data.join("xorg"), ctx.data.join("apport"), ctx.data.join("ubuntu-report")] {
        if !root.is_dir() {
            continue;
        }
        for entry in WalkDir::new(&root).max_depth(3).follow_links(false).into_iter().flatten() {
            if !entry.file_type().is_file() {
                continue;
            }
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if rotated_name(&name) || is_crash_file(&name) {
                paths.push(entry.path().to_path_buf());
            }
        }
    }

    paths.sort();
    paths.dedup();
    ctx.filter_paths(paths)
}

fn total(paths: &[PathBuf]) -> u64 {
    paths.iter().filter_map(|path| fs::metadata(path).ok()).map(|meta| meta.len()).sum()
}

pub struct HomeLogs;

impl Target for HomeLogs {
    fn id(&self) -> &'static str {
        "home-logs"
    }

    fn name(&self) -> &'static str {
        "Home logs & crash files"
    }

    fn description(&self) -> &'static str {
        "Old ~/.xsession-errors, rotated Xorg logs, and crash files under ~/.local/share"
    }

    fn category(&self) -> crate::target::Category {
        crate::target::Category::Logs
    }

    fn tags(&self) -> &'static [&'static str] {
        &["logs", "crash"]
    }

    fn scan(&self, ctx: &Ctx) -> Result<Scan> {
        let paths = candidates(ctx);
        let bytes = total(&paths);
        let mut details = Vec::new();
        if bytes > 0 {
            details.push(format!("{} old log or crash file(s): {}", paths.len(), human(bytes)));
            for path in paths.iter().take(20) {
                let size = fs::metadata(path).map(|meta| meta.len()).unwrap_or(0);
                details.push(format!("{}: {}", ctx.display_path(path), human(size)));
            }
        }
        Ok(Scan { bytes, details })
    }

    fn clean(&self, ctx: &Ctx, apply: bool) -> Result<Clean> {
        let paths = candidates(ctx);
        let bytes = total(&paths);
        if paths.is_empty() {
            return Ok(Clean { freed: 0, actions: vec!["nothing to remove".into()] });
        }
        if !apply {
            return Ok(Clean {
                freed:   bytes,
                actions: paths
                    .iter()
                    .map(|path| format!("would remove {}", ctx.display_path(path)))
                    .collect(),
            });
        }

        let mut actions = Vec::new();
        let mut removed = 0usize;
        for path in paths {
            match fs::remove_file(&path) {
                Ok(()) => removed += 1,
                Err(error) => {
                    actions.push(format!("failed to remove {}: {error}", ctx.display_path(&path)))
                }
            }
        }
        if removed > 0 {
            actions.insert(0, format!("removed {removed} old log or crash file(s)"));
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
    fn detects_crash_file_names() {
        assert!(is_crash_file("app.crash"));
        assert!(is_crash_file("core.DMP"));
        assert!(is_crash_file("program.core"));
        assert!(!is_crash_file("report.txt"));
    }
}
