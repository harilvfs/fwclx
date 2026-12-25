use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::size::{dir_size, human};
use crate::target::{Clean, Ctx, Scan, Target, has, run_capture};
use anyhow::Result;

pub struct Tmp;

const MAX_AGE_DAYS: u64 = 10;

fn roots() -> Vec<PathBuf> {
    let mut roots = vec![PathBuf::from("/tmp"), PathBuf::from("/var/tmp")];
    let prefix = std::env::var_os("PREFIX")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/data/data/com.termux/files/usr"));
    let termux_tmp = prefix.join("tmp");
    if termux_tmp.is_dir() {
        roots.push(termux_tmp);
    }
    roots.sort();
    roots.dedup();
    roots
}

fn is_protected_name(name: &str) -> bool {
    name.starts_with('.')
        || name.starts_with("systemd-private-")
        || name.starts_with("snap-private-tmp")
        || name.starts_with("tmux-")
        || name == "lost+found"
}

fn open_paths_from_proc() -> Option<BTreeSet<PathBuf>> {
    if !Path::new("/proc/self/fd").is_dir() {
        return None;
    }
    let mut open = BTreeSet::new();
    let Ok(processes) = fs::read_dir("/proc") else {
        return None;
    };
    for process in processes.flatten() {
        let pid = process.file_name();
        let pid = pid.to_string_lossy();
        if !pid.chars().all(|ch| ch.is_ascii_digit()) {
            continue;
        }
        let base = process.path();
        if let Ok(cwd) = fs::read_link(base.join("cwd"))
            && cwd.is_absolute()
        {
            open.insert(cwd);
        }
        if let Ok(fds) = fs::read_dir(base.join("fd")) {
            for fd in fds.flatten() {
                if let Ok(target) = fs::read_link(fd.path())
                    && target.is_absolute()
                {
                    open.insert(target);
                }
            }
        }
        if let Ok(maps) = fs::read_to_string(base.join("maps")) {
            for line in maps.lines() {
                if let Some(path) = line.split_whitespace().last()
                    && path.starts_with('/')
                {
                    open.insert(PathBuf::from(path));
                }
            }
        }
    }
    Some(open)
}

fn open_paths_from_lsof() -> Option<BTreeSet<PathBuf>> {
    if !has("lsof") {
        return None;
    }
    let output = run_capture("lsof", &["-F", "n"])?;
    let mut open = BTreeSet::new();
    for line in output.lines() {
        if let Some(path) = line.strip_prefix('n')
            && path.starts_with('/')
        {
            open.insert(PathBuf::from(path));
        }
    }
    Some(open)
}

fn open_paths() -> Option<BTreeSet<PathBuf>> {
    open_paths_from_proc().or_else(open_paths_from_lsof)
}

fn in_use(path: &Path, open: &BTreeSet<PathBuf>) -> bool {
    open.iter().any(|candidate| candidate == path || candidate.starts_with(path))
}

fn owned_and_stale(path: &Path, uid: u32, cutoff: SystemTime, open: &BTreeSet<PathBuf>) -> bool {
    use std::os::unix::fs::MetadataExt;

    let Ok(meta) = fs::symlink_metadata(path) else {
        return false;
    };
    if meta.uid() != uid {
        return false;
    }
    if meta.modified().ok().is_none_or(|modified| modified > cutoff) {
        return false;
    }
    let file_type = meta.file_type();
    if file_type.is_symlink() {
        return false;
    }
    if file_type.is_dir() {
        if in_use(path, open) {
            return false;
        }
        let Ok(entries) = fs::read_dir(path) else {
            return false;
        };
        for entry in entries.flatten() {
            if !owned_and_stale(&entry.path(), uid, cutoff, open) {
                return false;
            }
        }
        return true;
    }
    file_type.is_file() && !in_use(path, open)
}

fn stale_entries(ctx: &Ctx) -> Option<Vec<PathBuf>> {
    let cutoff = SystemTime::now().checked_sub(Duration::from_secs(MAX_AGE_DAYS * 24 * 60 * 60))?;
    let uid = unsafe { libc::geteuid() };
    let open = open_paths()?;

    let mut found = Vec::new();
    for root in roots() {
        let root = Path::new(&root);
        let Ok(entries) = fs::read_dir(root) else {
            continue;
        };
        let mut root_entries = Vec::new();
        for entry in entries.flatten() {
            let name = entry.file_name();
            if is_protected_name(&name.to_string_lossy()) {
                continue;
            }
            let path = entry.path();
            if owned_and_stale(&path, uid, cutoff, &open) {
                root_entries.push(path);
            }
        }
        root_entries.sort();
        found.extend(root_entries);
    }
    Some(ctx.filter_paths(found))
}

fn path_size(path: &Path) -> u64 {
    if path.is_dir() {
        dir_size(path)
    } else {
        fs::metadata(path).map(|meta| meta.len()).unwrap_or(0)
    }
}

impl Target for Tmp {
    fn id(&self) -> &'static str {
        "tmp"
    }

    fn name(&self) -> &'static str {
        "Stale temp files"
    }

    fn description(&self) -> &'static str {
        "Current user's unused files in /tmp, /var/tmp, and Termux $PREFIX/tmp older than 10 days"
    }

    fn category(&self) -> crate::target::Category {
        crate::target::Category::System
    }

    fn tags(&self) -> &'static [&'static str] {
        &["tmp"]
    }

    fn scan(&self, ctx: &Ctx) -> Result<Scan> {
        let Some(entries) = stale_entries(ctx) else {
            return Ok(Scan {
                bytes:   0,
                details: vec!["skipped: cannot check for open files on this system".into()],
            });
        };
        let mut bytes = 0;
        let mut sizes: Vec<(u64, PathBuf)> = Vec::new();
        for path in entries {
            let size = path_size(&path);
            bytes += size;
            sizes.push((size, path));
        }
        sizes.sort_by_key(|(size, _)| std::cmp::Reverse(*size));

        let mut details = Vec::new();
        if bytes > 0 {
            details.push(format!(
                "{} unused temp item(s) older than {MAX_AGE_DAYS} days",
                sizes.len()
            ));
            details.extend(
                sizes
                    .into_iter()
                    .take(20)
                    .map(|(size, path)| format!("{}: {}", path.display(), human(size))),
            );
        } else {
            details.push("no stale temp files owned by the current user".into());
        }

        Ok(Scan { bytes, details })
    }

    fn clean(&self, ctx: &Ctx, apply: bool) -> Result<Clean> {
        let Some(entries) = stale_entries(ctx) else {
            return Ok(Clean {
                freed:   0,
                actions: vec!["skipped: cannot check for open files on this system".into()],
            });
        };

        if entries.is_empty() {
            return Ok(Clean { freed: 0, actions: vec!["nothing to remove".into()] });
        }

        let bytes: u64 = entries.iter().map(|path| path_size(path)).sum();
        if !apply {
            return Ok(Clean {
                freed:   bytes,
                actions: vec![format!(
                    "would delete {} unused temp item(s) older than {MAX_AGE_DAYS} days",
                    entries.len()
                )],
            });
        }

        let mut actions = Vec::new();
        let mut removed = 0usize;
        for path in entries {
            let result =
                if path.is_dir() { fs::remove_dir_all(&path) } else { fs::remove_file(&path) };
            match result {
                Ok(()) => removed += 1,
                Err(error) => actions.push(format!("failed to remove {}: {error}", path.display())),
            }
        }
        if removed > 0 {
            actions.insert(0, format!("deleted {removed} unused temp item(s)"));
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
    fn skips_protected_temp_names() {
        assert!(is_protected_name(".X11-unix"));
        assert!(is_protected_name("systemd-private-abc"));
        assert!(is_protected_name("snap-private-tmp"));
        assert!(is_protected_name("tmux-1000"));
        assert!(!is_protected_name("build-cache"));
    }
}
