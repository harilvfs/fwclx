use std::path::{Path, PathBuf};

use anyhow::Result;
use walkdir::WalkDir;

use crate::size::human;
use crate::target::{Clean, Ctx, Scan, Target};

pub struct Leftovers;

fn parse_downloads(content: &str, home: &Path) -> Option<PathBuf> {
    for raw in content.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some(value) = line.strip_prefix("XDG_DOWNLOAD_DIR=") else {
            continue;
        };
        let value = value.trim().trim_matches('"');
        if value.is_empty() {
            continue;
        }
        if value == "$HOME" {
            return Some(home.to_path_buf());
        }
        for prefix in ["$HOME/", "${HOME}/", "~/"] {
            if let Some(relative) = value.strip_prefix(prefix) {
                return Some(home.join(relative));
            }
        }
        let path = PathBuf::from(value);
        if path.is_absolute() {
            return Some(path);
        }
    }
    None
}

fn downloads_dir(ctx: &Ctx) -> PathBuf {
    let config = ctx.config.join("user-dirs.dirs");
    std::fs::read_to_string(config)
        .ok()
        .and_then(|content| parse_downloads(&content, &ctx.home))
        .unwrap_or_else(|| ctx.home.join("Downloads"))
}

fn is_installer(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    let name = name.to_ascii_lowercase();
    const SUFFIXES: &[&str] = &[
        ".deb",
        ".rpm",
        ".apk",
        ".eopkg",
        ".xbps",
        ".pkg",
        ".txz",
        ".tgz",
        ".appimage",
        ".flatpak",
        ".flatpakref",
        ".snap",
        ".iso",
        ".img",
        ".raw",
    ];
    name.contains(".pkg.tar.") || SUFFIXES.iter().any(|suffix| name.ends_with(suffix))
}

impl Target for Leftovers {
    fn id(&self) -> &'static str {
        "leftovers"
    }

    fn name(&self) -> &'static str {
        "Leftovers (review)"
    }

    fn description(&self) -> &'static str {
        "Downloaded package, disk image, and installer files in Downloads; never auto-deleted"
    }

    fn category(&self) -> crate::target::Category {
        crate::target::Category::System
    }

    fn tags(&self) -> &'static [&'static str] {
        &["downloads", "report"]
    }

    fn safe_default(&self) -> bool {
        false
    }

    fn warning(&self) -> Option<&'static str> {
        Some(
            "Report only. Review downloaded package and installer files in Downloads and delete them manually.",
        )
    }

    fn scan(&self, ctx: &Ctx) -> Result<Scan> {
        let directory = downloads_dir(ctx);
        if !directory.is_dir() {
            return Ok(Scan::default());
        }

        let entries: Vec<(u64, PathBuf)> = WalkDir::new(&directory)
            .max_depth(1)
            .follow_links(false)
            .into_iter()
            .filter_map(|entry| entry.ok())
            .filter(|entry| entry.file_type().is_file())
            .filter(|entry| is_installer(entry.path()))
            .filter_map(|entry| {
                let size = entry.metadata().ok()?.len();
                Some((size, entry.path().to_path_buf()))
            })
            .collect();
        let filtered = ctx.filter_paths(entries.iter().map(|(_, path)| path.clone()).collect());
        let mut entries: Vec<(u64, PathBuf)> =
            entries.into_iter().filter(|(_, path)| filtered.contains(path)).collect();

        if entries.is_empty() {
            return Ok(Scan::default());
        }

        let total: u64 = entries.iter().map(|(size, _)| size).sum();
        let count = entries.len();
        entries.sort_by_key(|entry| std::cmp::Reverse(entry.0));
        entries.truncate(20);

        let mut details =
            vec![format!("{count} package/installer file(s), {} reviewable", human(total))];
        details.extend(entries.into_iter().map(|(size, path)| {
            format!("{}: {} (review manually)", ctx.display_path(&path), human(size))
        }));

        Ok(Scan { bytes: 0, details })
    }

    fn clean(&self, _ctx: &Ctx, _apply: bool) -> Result<Clean> {
        Ok(Clean {
            freed:   0,
            actions: vec!["report-only: review downloaded packages and installers manually".into()],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_installer_files() {
        assert!(is_installer(Path::new("app.deb")));
        assert!(is_installer(Path::new("app.pkg.tar.zst")));
        assert!(is_installer(Path::new("app.AppImage")));
        assert!(is_installer(Path::new("disk.img")));
        assert!(is_installer(Path::new("installer.flatpak")));
        assert!(!is_installer(Path::new("notes.txt")));
    }

    #[test]
    fn parses_xdg_download_directory() {
        let home = Path::new("/home/user");
        assert_eq!(
            parse_downloads("# comment\nXDG_DOWNLOAD_DIR=\"$HOME/Incoming\"\n", home),
            Some(PathBuf::from("/home/user/Incoming"))
        );
        assert_eq!(
            parse_downloads("XDG_DOWNLOAD_DIR=\"${HOME}/Files\"\n", home),
            Some(PathBuf::from("/home/user/Files"))
        );
        assert_eq!(
            parse_downloads("XDG_DOWNLOAD_DIR=\"/tmp/downloads\"\n", home),
            Some(PathBuf::from("/tmp/downloads"))
        );
        assert_eq!(parse_downloads("XDG_DOWNLOAD_DIR=\"relative\"\n", home), None);
    }
}
