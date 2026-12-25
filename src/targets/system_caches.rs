use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::distro::Family;
use crate::size::{dir_size, human};
use crate::target::{Clean, Ctx, Scan, Target, privilege_command};

const PATHS: &[&str] = &[
    "/var/cache/appstream",
    "/var/cache/app-info",
    "/var/cache/PackageKit",
    "/var/cache/fwupd",
    "/var/cache/fontconfig",
    "/var/cache/man",
    "/var/cache/swcatalog",
    "/var/cache/apt-xapian-index",
    "/var/cache/command-not-found",
    "/var/cache/ldconfig",
];

fn is_real_dir(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir() && !meta.file_type().is_symlink())
}

fn paths(ctx: &Ctx) -> Vec<PathBuf> {
    let paths: Vec<PathBuf> =
        PATHS.iter().map(PathBuf::from).filter(|path| is_real_dir(path)).collect();
    ctx.filter_paths(paths)
}

pub struct SystemCaches;

impl Target for SystemCaches {
    fn id(&self) -> &'static str {
        "system-caches"
    }

    fn name(&self) -> &'static str {
        "System caches"
    }

    fn description(&self) -> &'static str {
        "Regenerable system caches under /var/cache (appstream, PackageKit, fwupd, fontconfig, man, ...)"
    }

    fn category(&self) -> crate::target::Category {
        crate::target::Category::System
    }

    fn tags(&self) -> &'static [&'static str] {
        &["root"]
    }

    fn safe_default(&self) -> bool {
        false
    }

    fn warning(&self) -> Option<&'static str> {
        Some(
            "Opt-in and requires root. Removes only allowlisted regenerable caches under /var/cache; packages, config, and debconf data stay untouched.",
        )
    }

    fn privileged(&self, ctx: &Ctx) -> bool {
        ctx.distro.family != Family::Termux
    }

    fn scan(&self, ctx: &Ctx) -> Result<Scan> {
        let mut bytes = 0;
        let mut details = Vec::new();
        for path in paths(ctx) {
            let size = dir_size(&path);
            if size > 0 {
                bytes += size;
                details.push(format!("{}: {}", path.display(), human(size)));
            }
        }
        Ok(Scan { bytes, details })
    }

    fn clean(&self, ctx: &Ctx, apply: bool) -> Result<Clean> {
        let existing: Vec<PathBuf> = paths(ctx);
        if existing.is_empty() {
            return Ok(Clean { freed: 0, actions: vec!["nothing to remove".into()] });
        }
        let before = self.scan(ctx)?.bytes;

        if !apply {
            return Ok(Clean {
                freed:   before,
                actions: existing
                    .iter()
                    .map(|path| format!("would remove {}", path.display()))
                    .collect(),
            });
        }

        let Some(mut command) = privilege_command("rm") else {
            return Ok(Clean {
                freed:   0,
                actions: vec!["skipped: no sudo or doas available".into()],
            });
        };
        command.arg("-rf").args(&existing);
        let status = command.status()?;
        let after = self.scan(ctx)?.bytes;
        Ok(Clean {
            freed:   before.saturating_sub(after),
            actions: vec![format!("removed system caches ({status})")],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_safe_allowlist_only() {
        assert!(PATHS.contains(&"/var/cache/fontconfig"));
        assert!(PATHS.contains(&"/var/cache/man"));
        assert!(PATHS.contains(&"/var/cache/swcatalog"));
        assert!(!PATHS.contains(&"/var/cache/debconf"));
        assert!(!PATHS.contains(&"/var/cache/apt"));
        assert!(!PATHS.contains(&"/var/cache/pacman/pkg"));
    }
}
