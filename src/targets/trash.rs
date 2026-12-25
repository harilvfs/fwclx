use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::size::human;
use crate::target::{Clean, Ctx, Scan, Target, has, run_capture};

pub struct Trash;

fn unescape_mount(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'\\'
            && index + 3 < bytes.len()
            && bytes[index + 1..=index + 3].iter().all(|byte| (b'0'..=b'7').contains(byte))
        {
            let value = (bytes[index + 1] - b'0') * 64
                + (bytes[index + 2] - b'0') * 8
                + (bytes[index + 3] - b'0');
            out.push(value);
            index += 4;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn parse_mountinfo(content: &str) -> Vec<PathBuf> {
    content
        .lines()
        .filter_map(|line| line.split_whitespace().nth(4))
        .map(|mount| PathBuf::from(unescape_mount(mount)))
        .collect()
}

fn parse_mtab(content: &str) -> Vec<PathBuf> {
    content
        .lines()
        .filter_map(|line| {
            if let Some((_, rest)) = line.split_once(" on ") {
                let mount = rest.split(" (").next()?;
                let mount = mount.split(" type ").next()?.trim();
                Some(PathBuf::from(unescape_mount(mount)))
            } else {
                line.split_whitespace().nth(1).map(|mount| PathBuf::from(unescape_mount(mount)))
            }
        })
        .collect()
}

fn mount_points() -> Vec<PathBuf> {
    if let Ok(content) = fs::read_to_string("/proc/self/mountinfo") {
        let mounts = parse_mountinfo(&content);
        if !mounts.is_empty() {
            return mounts;
        }
    }
    if let Ok(content) = fs::read_to_string("/etc/mtab") {
        let mounts = parse_mtab(&content);
        if !mounts.is_empty() {
            return mounts;
        }
    }
    if has("mount") {
        return run_capture("mount", &[]).map(|content| parse_mtab(&content)).unwrap_or_default();
    }
    Vec::new()
}

fn is_real_dir(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir() && !meta.file_type().is_symlink())
}

fn dirs(ctx: &Ctx) -> Vec<PathBuf> {
    let mut dirs =
        vec![ctx.data.join("Trash/files"), ctx.data.join("Trash/info"), ctx.home.join(".Trash")];
    let uid = unsafe { libc::geteuid() };

    for mount in mount_points() {
        if !mount.is_dir() {
            continue;
        }
        let root = mount.join(format!(".Trash-{uid}"));
        if is_real_dir(&root) {
            dirs.push(root.join("files"));
            dirs.push(root.join("info"));
        }
    }

    let mut seen = BTreeSet::new();
    dirs.into_iter().filter(|dir| seen.insert(dir.clone())).collect()
}

impl Target for Trash {
    fn id(&self) -> &'static str {
        "trash"
    }

    fn name(&self) -> &'static str {
        "Trash"
    }

    fn description(&self) -> &'static str {
        "Files in the user's trash (freedesktop spec, ~/.Trash, and mounted drives)"
    }

    fn category(&self) -> crate::target::Category {
        crate::target::Category::System
    }

    fn tags(&self) -> &'static [&'static str] {
        &["trash"]
    }

    fn scan(&self, ctx: &Ctx) -> Result<Scan> {
        let mut bytes = 0;
        let mut details = Vec::new();

        for dir in dirs(ctx) {
            if !is_real_dir(&dir) {
                continue;
            }
            let entries: Vec<PathBuf> = fs::read_dir(&dir)
                .map(|read| read.flatten().map(|entry| entry.path()).collect())
                .unwrap_or_default();
            let mut entries = ctx.filter_paths(entries);
            entries.sort();
            if entries.is_empty() {
                continue;
            }
            let size: u64 = entries.iter().map(|path| crate::size::dir_size(path)).sum();
            bytes += size;
            details.push(format!(
                "{}: {} item(s), {}",
                ctx.display_path(&dir),
                entries.len(),
                human(size)
            ));
        }

        Ok(Scan { bytes, details })
    }

    fn clean(&self, ctx: &Ctx, apply: bool) -> Result<Clean> {
        let before = self.scan(ctx)?.bytes;

        if !apply {
            return Ok(Clean {
                freed:   before,
                actions: vec!["would empty the user's trash".into()],
            });
        }

        for dir in dirs(ctx) {
            if !is_real_dir(&dir) {
                continue;
            }
            if let Ok(entries) = fs::read_dir(&dir) {
                let paths: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
                for path in ctx.filter_paths(paths) {
                    if path.is_dir() {
                        let _ = fs::remove_dir_all(&path);
                    } else {
                        let _ = fs::remove_file(&path);
                    }
                }
            }
        }

        let freed = before.saturating_sub(self.scan(ctx)?.bytes);
        Ok(Clean { freed, actions: vec!["emptied trash".into()] })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_mount_info_and_escapes() {
        let content =
            "36 35 98:0 /mnt1 /media/My\\040Drive rw,noatime master:1 - ext4 /dev/sda1 rw\n";
        assert_eq!(parse_mountinfo(content), vec![PathBuf::from("/media/My Drive")]);
    }

    #[test]
    fn parses_mtab_mount_points() {
        let content = "/dev/sda1 on /mnt/usb type ext4 (rw)\n/dev/sdb1 /mnt/other ext4 rw 0 0\n";
        assert_eq!(
            parse_mtab(content),
            vec![PathBuf::from("/mnt/usb"), PathBuf::from("/mnt/other")]
        );
    }
}
