use std::path::PathBuf;

use anyhow::Result;
use walkdir::WalkDir;

use crate::distro::Family;
use crate::size::human;
use crate::target::{Clean, Ctx, Scan, Target, privilege_command};

pub struct Logs;

pub(crate) fn rotated_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if [".gz", ".bz2", ".xz", ".zst", ".lz4", ".old"].iter().any(|suffix| lower.ends_with(suffix)) {
        return true;
    }
    name.rsplit_once('.')
        .is_some_and(|(_, ext)| !ext.is_empty() && ext.chars().all(|ch| ch.is_ascii_digit()))
}

fn files_in(root: &str, max_depth: Option<usize>, rotated: bool) -> Vec<PathBuf> {
    let mut walker = WalkDir::new(root).follow_links(false);
    if let Some(depth) = max_depth {
        walker = walker.max_depth(depth);
    }
    walker
        .into_iter()
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_type().is_file())
        .filter(|entry| !entry.path().starts_with("/var/log/journal"))
        .filter(|entry| !rotated || rotated_name(&entry.file_name().to_string_lossy()))
        .map(|entry| entry.path().to_path_buf())
        .collect()
}

fn crash_files() -> Vec<PathBuf> {
    let mut files = files_in("/var/lib/systemd/coredump", None, false);
    for root in ["/var/crash", "/var/spool/crash"] {
        files.extend(files_in(root, Some(2), false).into_iter().filter(|path| {
            path.extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("crash"))
        }));
    }
    files
}

fn total(paths: &[PathBuf]) -> u64 {
    paths.iter().filter_map(|path| std::fs::metadata(path).ok()).map(|meta| meta.len()).sum()
}

impl Target for Logs {
    fn id(&self) -> &'static str {
        "logs"
    }

    fn name(&self) -> &'static str {
        "Rotated logs & coredumps"
    }

    fn description(&self) -> &'static str {
        "Rotated /var/log files (*.gz, *.bz2, *.old, *.1, ...) and crash/coredump files"
    }

    fn category(&self) -> crate::target::Category {
        crate::target::Category::Logs
    }

    fn tags(&self) -> &'static [&'static str] {
        &["system"]
    }

    fn privileged(&self, ctx: &Ctx) -> bool {
        ctx.distro.family != Family::Termux
    }

    fn scan(&self, ctx: &Ctx) -> Result<Scan> {
        let logs = ctx.filter_paths(files_in("/var/log", Some(2), true));
        let cores = ctx.filter_paths(crash_files());
        let log_bytes = total(&logs);
        let core_bytes = total(&cores);

        let mut details = Vec::new();
        if log_bytes > 0 {
            details.push(format!("rotated /var/log: {}", human(log_bytes)));
        }
        if core_bytes > 0 {
            details.push(format!("crash/coredump files: {}", human(core_bytes)));
        }

        Ok(Scan { bytes: log_bytes + core_bytes, details })
    }

    fn clean(&self, ctx: &Ctx, apply: bool) -> Result<Clean> {
        let logs = ctx.filter_paths(files_in("/var/log", Some(2), true));
        let cores = ctx.filter_paths(crash_files());
        let bytes = total(&logs) + total(&cores);

        if logs.is_empty() && cores.is_empty() {
            return Ok(Clean { freed: 0, actions: vec!["nothing to remove".into()] });
        }

        if !apply {
            return Ok(Clean {
                freed:   bytes,
                actions: vec![
                    format!("would delete {} rotated /var/log file(s)", logs.len()),
                    format!("would delete {} crash/coredump file(s)", cores.len()),
                ],
            });
        }

        let mut paths = logs;
        paths.extend(cores);

        let Some(mut command) = privilege_command("rm") else {
            return Ok(Clean {
                freed:   0,
                actions: vec!["skipped: no sudo or doas available".into()],
            });
        };
        command.arg("-f").args(&paths);

        match command.status() {
            Ok(status) => {
                let after = self.scan(ctx)?.bytes;
                Ok(Clean {
                    freed:   bytes.saturating_sub(after),
                    actions: vec![format!(
                        "deleted rotated logs and crash/coredump files ({status})"
                    )],
                })
            }
            Err(error) => Ok(Clean {
                freed:   0,
                actions: vec![format!("failed to delete logs and crash/coredump files: {error}")],
            }),
        }
    }
}
